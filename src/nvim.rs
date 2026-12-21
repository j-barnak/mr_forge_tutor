//! Embedded Neovim: one `nvim --embed` process per editor pane.
//!
//! [`spawn`] starts the process and attaches a linegrid UI. Redraw batches and
//! buffer-text notifications come back on a channel; [`NvimClient`] is the
//! handle the rest of the app uses to read, replace and save the buffer.

use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use nvim_rs::{compat::tokio::Compat, create::tokio as create, Handler, Neovim, UiAttachOptions};
use rmpv::Value;
use tokio::process::{ChildStdin, Command};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

type Writer = Compat<ChildStdin>;

/// What an editor process reports back to the app.
#[derive(Debug)]
pub enum NvimEvent {
    /// A batch of UI `redraw` events, already converted to JSON for the renderer.
    Redraw(serde_json::Value),
    /// The buffer text changed (full text, sent on every change).
    Text(String),
    /// The buffer was written to disk; `true` if the editor did it by itself (autosave).
    Saved(bool),
    /// The cursor moved to this 1-based line.
    Cursor(usize),
    /// The user ran `:Forge <command>` (for mappings in their vimrc).
    Command(String),
    /// An autosave did not reach the disk (full disk, folder gone).
    SaveFailed(String),
    /// The user's vimrc has a mistake; the editor runs on the defaults plus whatever loaded.
    VimrcError(String),
    /// The process exited (`:q`, crash); the pane restarts it.
    Exited,
}

#[derive(Clone)]
struct Bridge {
    tx: UnboundedSender<NvimEvent>,
}

impl Handler for Bridge {
    type Writer = Writer;

    async fn handle_notify(&self, name: String, args: Vec<Value>, _nvim: Neovim<Writer>) {
        let event = match name.as_str() {
            "redraw" => match serde_json::to_value(&args) {
                Ok(v) => NvimEvent::Redraw(v),
                Err(_) => return,
            },
            "forge_text" => {
                let text = args.first().and_then(Value::as_str).unwrap_or_default();
                NvimEvent::Text(text.to_string())
            }
            "forge_saved" => NvimEvent::Saved(args.first().and_then(Value::as_bool).unwrap_or(false)),
            "forge_cursor" => NvimEvent::Cursor(args.first().and_then(Value::as_u64).unwrap_or(1) as usize),
            "forge_save_failed" => NvimEvent::SaveFailed(args.first().and_then(Value::as_str).unwrap_or_default().to_string()),
            "forge_cmd" => NvimEvent::Command(args.first().and_then(Value::as_str).unwrap_or_default().to_string()),
            _ => return,
        };
        let _ = self.tx.send(event);
    }
}

/// Handle to a running editor. Cheap to clone.
#[derive(Clone)]
pub struct NvimClient {
    nvim: Neovim<Writer>,
}

impl PartialEq for NvimClient {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

/// Lua run once per process: report text changes and saves to the app, and
/// keep the file in step with edits made from outside (the tutor, git sync).
const SETUP_LUA: &str = r#"
-- Built-in defaults. The user's vimrc is sourced after these and may change any of them.
function ForgeDefaults()
  vim.o.swapfile = false
  vim.o.autoread = true
  vim.o.hidden = true
  vim.o.number = false
  -- A narrow gutter, so text does not sit against the pane's edge; lint marks go there too.
  vim.o.signcolumn = 'yes'

  vim.o.linebreak = true
  vim.o.breakindent = true
  vim.o.expandtab = true
  vim.o.shiftwidth = 2
  vim.o.tabstop = 2
  vim.o.ignorecase = true
  vim.o.smartcase = true
  vim.o.scrolloff = 3
  -- Yanks reach the system clipboard (below); deletes and changes leave it alone.
  vim.o.clipboard = ''
  vim.o.laststatus = 0
  vim.o.ruler = false
  vim.o.shortmess = 'filnxtToOFIW'
  -- Undo survives switching chapters and restarting the app.
  vim.o.undofile = true
  -- Saves reach the disk before they count, and never truncate the old file first.
  vim.o.fsync = true
  vim.o.writebackup = true
  vim.o.backupcopy = 'no'
  vim.o.updatetime = 1000
end
ForgeDefaults()
local group = vim.api.nvim_create_augroup('forge', { clear = true })
local function send_text()
  local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
  vim.rpcnotify(0, 'forge_text', table.concat(lines, '\n'))
end
vim.api.nvim_create_autocmd({ 'TextChanged', 'TextChangedI', 'TextChangedP', 'BufEnter' }, {
  group = group, callback = send_text,
})
-- Autosave: a pause in typing, leaving insert mode, or leaving the pane.
vim.g.forge_auto = false
function ForgeAutosave()
  if vim.bo.modified and vim.bo.buftype == '' and vim.fn.expand('%') ~= '' then
    vim.g.forge_auto = true
    local ok, err = pcall(vim.cmd, 'silent update')
    vim.g.forge_auto = false
    if not ok then vim.rpcnotify(0, 'forge_save_failed', tostring(err)) end
  end
end
vim.api.nvim_create_autocmd({ 'InsertLeave', 'FocusLost', 'CursorHold', 'CursorHoldI' }, {
  -- nested, so the write still announces itself (BufWritePost) from inside this event.
  group = group, nested = true, callback = function() ForgeAutosave() end,
})
vim.api.nvim_create_autocmd('BufWritePost', {
  group = group, callback = function()
    vim.rpcnotify(0, 'forge_saved', vim.g.forge_auto)
    -- The app says what was saved; Vim's own line would show where the file lives.
    vim.schedule(function() vim.cmd("echo ''") end)
  end,
})
local last_line = 0
vim.api.nvim_create_autocmd({ 'CursorMoved', 'CursorMovedI', 'BufEnter' }, {
  group = group, callback = function()
    local line = vim.api.nvim_win_get_cursor(0)[1]
    if line ~= last_line then
      last_line = line
      vim.rpcnotify(0, 'forge_cursor', line)
    end
  end,
})
-- Yanks go to the system clipboard. A delete or a change never replaces what was copied.
vim.api.nvim_create_autocmd('TextYankPost', {
  group = group, callback = function()
    local e = vim.v.event
    if e.operator == 'y' and e.regname == '' and not vim.o.clipboard:find('unnamed') then
      if pcall(vim.fn.setreg, '+', e.regcontents, e.regtype) then
        vim.g.forge_clip = table.concat(e.regcontents, '\n')
      end
    end
  end,
})
-- Entering a pane: what was copied elsewhere since last time is what `p` puts.
function ForgeClipIn()
  if vim.o.clipboard:find('unnamed') then return end
  local ok, c = pcall(vim.fn.getreg, '+', 1, true)
  if not ok or type(c) ~= 'table' or #c == 0 then return end
  local s = table.concat(c, '\n')
  if s ~= '' and s ~= vim.g.forge_clip then
    vim.g.forge_clip = s
    pcall(vim.fn.setreg, '"', c, vim.fn.getregtype('+'))
  end
end
-- :wq and :x save, then close the pane the way :q does.
vim.api.nvim_create_user_command('ForgeWq', function()
  pcall(vim.cmd, 'silent update')
  vim.rpcnotify(0, 'forge_cmd', 'close')
end, {})
-- :Forge next, :Forge drill all, ... so a vimrc can map keys to app commands.
vim.api.nvim_create_user_command('Forge', function(o) vim.rpcnotify(0, 'forge_cmd', o.args) end, { nargs = '+' })
-- Ctrl+h/j/k/l move between panes from normal mode.
function ForgeKeys()
  for _, k in ipairs({ 'h', 'j', 'k', 'l' }) do
    vim.keymap.set('n', '<C-' .. k .. '>', function() vim.rpcnotify(0, 'forge_cmd', 'go ' .. k) end, { silent = true })
  end
  -- Typed at Vim's own `:` line, a word means what it means in the app.
  local function ex(name, to)
    vim.cmd(string.format("cnoreabbrev <expr> %s (getcmdtype() ==# ':' && getcmdline() ==# '%s') ? '%s' : '%s'", name, name, to, name))
  end
  -- Closing: the pane goes, the app stays.
  ex('q', 'Forge close'); ex('quit', 'Forge close'); ex('wq', 'ForgeWq'); ex('x', 'ForgeWq')
  vim.keymap.set('n', 'ZZ', '<Cmd>ForgeWq<CR>', { silent = true })
  vim.keymap.set('n', 'ZQ', '<Cmd>Forge close<CR>', { silent = true })
  for _, name in ipairs({ 'next', 'drill', 'review', 'submit', 'hint', 'skip', 'done', 'wip', 'study', 'text', 'mastery',
                          'paste', 'card', 'vet', 'send', 'today', 'goals', 'home', 'focus', 'export', 'sync' }) do
    ex(name, 'Forge ' .. name)
  end
end
ForgeKeys()
-- Source the user's vimrc. A mistake in it is reported, never fatal.
function ForgeVimrc(path)
  -- Start from the defaults each time, so a line removed from the vimrc stops applying.
  ForgeDefaults()
  vim.cmd('silent! mapclear | silent! mapclear! | silent! abclear')
  ForgeKeys()
  if vim.fn.filereadable(path) == 0 then return '' end
  local ok, err = pcall(vim.cmd.source, vim.fn.fnameescape(path))
  if ok then return '' end
  -- "line 12: E492: Not an editor command: ..." without the file's location.
  local text = tostring(err):gsub('^.-,%s*(line %d+)', '%1'):gsub('Vim:', ''):gsub('Vim%(.-%):', '')
  return text
end
send_text()
"#;

/// Path of the user's vimrc for the app's editors, created with a commented
/// starter on first run. Kept apart from the user's main Neovim config.
pub fn vimrc_path() -> PathBuf {
    let dir = dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("mr_forge_fire");
    dir.join("vimrc")
}

const DEFAULT_VIMRC: &str = r#"" Your Vim settings for every editor in Mr. Forge Fire. Plain Vimscript.
" Saving this file (:w) applies it to all open editors at once.
" The app already sets sensible defaults and autosaves; add only what you want different.

" set number
" inoremap jk <Esc>

" App commands are available as :Forge <command>, for example:
" nnoremap <leader>n <Cmd>Forge next<CR>
" nnoremap <leader>s <Cmd>Forge submit<CR>
"#;

pub fn ensure_vimrc() -> PathBuf {
    let path = vimrc_path();
    // A starter written by an earlier version and never edited is replaced.
    let untouched = std::fs::read_to_string(&path).is_ok_and(|t| t.starts_with("\" Mr. Forge Fire editor config") && !t.contains("inoremap") || t.contains("\" inoremap jk <Esc>\n\" App commands") && t.contains("autocmd InsertLeave,FocusLost * silent! update"));
    if !path.exists() || untouched {
        let _ = forge_core::safe::write_atomic(&path, DEFAULT_VIMRC);
    }
    path
}

/// Start an editor on `file` and attach a `cols` x `rows` grid UI.
/// The Neovim shipped beside the app, else the one on PATH.
fn editor_binary() -> std::path::PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("nvim/bin/nvim")))
        .filter(|bundled| bundled.exists())
        .unwrap_or_else(|| "nvim".into())
}

pub async fn spawn(
    file: &Path,
    cols: i64,
    rows: i64,
) -> Result<(NvimClient, UnboundedReceiver<NvimEvent>)> {
    let (tx, rx) = unbounded_channel();
    let client_tx = tx.clone();
    let vimrc = ensure_vimrc();
    // Started bare: the app's defaults go in first, then the user's vimrc is
    // sourced under a guard, so a mistake in it cannot stop the editor.
    let mut cmd = Command::new(editor_binary());
    cmd.arg("--embed").arg("-u").arg("NONE").arg("-i").arg("NONE").arg("--").arg(file);
    cmd.kill_on_drop(true);
    if let Some(dir) = file.parent() {
        cmd.current_dir(dir);
    }
    let (nvim, io, child) = create::new_child_cmd(&mut cmd, Bridge { tx: tx.clone() })
        .await
        .context("could not start the editor (Neovim)")?;

    // Report the exit and keep the child owned until then, so it is killed
    // when the app goes away.
    tokio::spawn(async move {
        let _ = io.await;
        drop(child);
        let _ = tx.send(NvimEvent::Exited);
    });

    let mut opts = UiAttachOptions::new();
    opts.set_rgb(true).set_linegrid_external(true);
    nvim.ui_attach(cols, rows, &opts).await.map_err(|e| anyhow!("ui_attach: {e}"))?;
    nvim.exec_lua(SETUP_LUA, vec![]).await.map_err(|e| anyhow!("setup: {e}"))?;
    let client = NvimClient { nvim };
    if let Some(problem) = client.apply_vimrc().await {
        let _ = client_tx.send(NvimEvent::VimrcError(problem));
    }
    let _ = vimrc;
    Ok((client, rx))
}

impl NvimClient {
    pub async fn input(&self, keys: &str) {
        let _ = self.nvim.input(keys).await;
    }

    pub async fn resize(&self, cols: i64, rows: i64) {
        let _ = self.nvim.ui_try_resize(cols, rows).await;
    }

    pub async fn mouse(&self, button: &str, action: &str, row: i64, col: i64) {
        let _ = self.nvim.input_mouse(button, action, "", 0, row, col).await;
    }

    pub async fn paste(&self, text: &str) {
        let _ = self.nvim.paste(text, true, -1).await;
    }

    /// Source the user's vimrc again. Returns the problem, if it has one.
    pub async fn apply_vimrc(&self) -> Option<String> {
        let path = vimrc_path().to_string_lossy().to_string();
        match self.lua("return ForgeVimrc(...)", vec![Value::from(path)]).await {
            Ok(v) => v.as_str().filter(|s| !s.is_empty()).map(str::to_string),
            // An editor that has already gone has nothing to apply.
            Err(_) => None,
        }
    }

    /// Put text in the buffer without saving it (unsaved work brought back after a crash).
    pub async fn restore_unsaved(&self, text: &str) -> Result<()> {
        let buf = self.nvim.get_current_buf().await.map_err(|e| anyhow!("{e}"))?;
        let lines: Vec<String> = text.trim_end_matches('\n').split('\n').map(str::to_string).collect();
        buf.set_lines(0, -1, false, lines).await.map_err(|e| anyhow!("{e}"))
    }

    /// Save the way autosave does: quietly, and marked as not asked for.
    pub async fn autosave(&self) {
        let _ = self.lua("ForgeAutosave()", vec![]).await;
    }

    /// Full text of the current buffer (what is on screen, saved or not).
    pub async fn text(&self) -> Result<String> {
        let buf = self.nvim.get_current_buf().await.map_err(|e| anyhow!("{e}"))?;
        let lines = buf.get_lines(0, -1, false).await.map_err(|e| anyhow!("{e}"))?;
        Ok(lines.join("\n"))
    }

    /// Replace the whole buffer and write it to disk. Undo history is kept.
    pub async fn set_text(&self, text: &str) -> Result<()> {
        let buf = self.nvim.get_current_buf().await.map_err(|e| anyhow!("{e}"))?;
        let lines: Vec<String> = text.trim_end_matches('\n').split('\n').map(str::to_string).collect();
        buf.set_lines(0, -1, false, lines).await.map_err(|e| anyhow!("{e}"))?;
        self.save().await
    }

    pub async fn save(&self) -> Result<()> {
        self.command("silent! write").await
    }

    /// Save, and say so if it did not work.
    pub async fn save_checked(&self) -> Result<()> {
        self.command("write").await
    }

    /// Show another file in this pane, having saved the current one.
    pub async fn open_checked(&self, file: &Path) -> Result<()> {
        self.lua("vim.cmd.edit(vim.fn.fnameescape(...))", vec![rmpv::Value::from(file.to_string_lossy().to_string())]).await.map(|_| ())
    }

    /// Pick up a file that was changed on disk by the app.
    pub async fn reload(&self) -> Result<()> {
        self.command("silent! checktime").await
    }

    pub async fn command(&self, cmd: &str) -> Result<()> {
        self.nvim.command(cmd).await.map_err(|e| anyhow!("{e}"))
    }

    /// Run Lua in the editor, e.g. to set diagnostics.
    pub async fn lua(&self, code: &str, args: Vec<Value>) -> Result<Value> {
        self.nvim.exec_lua(code, args).await.map_err(|e| anyhow!("{e}"))
    }
}

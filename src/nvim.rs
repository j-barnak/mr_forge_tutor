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

/// How long the app waits for an editor before it carries on without it.
const WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// What an editor process reports back to the app.
#[derive(Debug)]
pub enum NvimEvent {
    /// A batch of UI `redraw` events, already converted to JSON for the renderer.
    Redraw(serde_json::Value),
    /// The buffer text changed (full text, sent on every change).
    /// The pane's text as it is now, and the file it belongs to.
    Text(String, PathBuf),
    /// The buffer was written to disk; `true` if the editor did it by itself (autosave).
    /// A file was written (true: by the quiet save).
    Saved(bool, PathBuf),
    /// The cursor moved to this 1-based line.
    Cursor(usize),
    /// The user ran `:Forge <command>` (for mappings in their vimrc).
    Command(String),
    /// An autosave did not reach the disk (full disk, folder gone).
    SaveFailed(String),
    /// The user's vimrc has a mistake; the editor runs on the defaults plus whatever loaded.
    VimrcError(String),
    /// A quiet line for the status bar: the editor put something back the way the app keeps it.
    Say(String),
    /// Text typed in a buffer that is not the pane's own, handed over before that buffer was closed.
    Stray(String),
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
                NvimEvent::Text(text.to_string(), PathBuf::from(args.get(1).and_then(Value::as_str).unwrap_or_default()))
            }
            "forge_saved" => NvimEvent::Saved(args.first().and_then(Value::as_bool).unwrap_or(false), PathBuf::from(args.get(1).and_then(Value::as_str).unwrap_or_default())),
            "forge_cursor" => NvimEvent::Cursor(args.first().and_then(Value::as_u64).unwrap_or(1) as usize),
            "forge_save_failed" => NvimEvent::SaveFailed(args.first().and_then(Value::as_str).unwrap_or_default().to_string()),
            "forge_say" => NvimEvent::Say(args.first().and_then(Value::as_str).unwrap_or_default().to_string()),
            "forge_stray" => NvimEvent::Stray(args.first().and_then(Value::as_str).unwrap_or_default().to_string()),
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
    /// The file this pane is showing now (it changes when another chapter is opened in it).
    file: std::sync::Arc<std::sync::Mutex<PathBuf>>,
    /// False once the process has gone, or its pane is going: nothing more is asked of it.
    alive: std::sync::Arc<std::sync::atomic::AtomicBool>,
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
-- One pane, one text. The app reads, replaces and saves that text's buffer by
-- handle, so nothing else that Vim can show (the command-line window, help, a
-- split, a terminal, another file) is ever read or written in its place.
vim.g.forge_file = vim.api.nvim_buf_get_name(0)
vim.g.forge_buf = vim.api.nvim_get_current_buf()
vim.g.forge_busy = false
local function own()
  local b = vim.g.forge_buf
  if b and vim.api.nvim_buf_is_valid(b) and vim.api.nvim_buf_is_loaded(b) then return b end
end
local function send_text()
  local b = own()
  if not b or vim.api.nvim_get_current_buf() ~= b then return end
  local lines = vim.api.nvim_buf_get_lines(b, 0, -1, false)
  -- With the name of the file it belongs to: a safety copy is never filed under another chapter.
  vim.rpcnotify(0, 'forge_text', table.concat(lines, '\n'), vim.api.nvim_buf_get_name(b))
end
vim.api.nvim_create_autocmd({ 'TextChanged', 'TextChangedI', 'TextChangedP', 'BufEnter' }, {
  group = group, callback = send_text,
})
-- Autosave: a pause in typing, leaving insert mode, or leaving the pane.
vim.g.forge_auto = false
-- The pane's text is always an ordinary file that can be changed and saved, whatever was set by hand.
function ForgeOwnOptions(b)
  pcall(function()
    if vim.bo[b].buftype ~= '' then vim.bo[b].buftype = '' end
    if vim.bo[b].readonly then vim.bo[b].readonly = false end
    if not vim.bo[b].modifiable then vim.bo[b].modifiable = true end
  end)
end
local function own_options_ok(b)
  return vim.bo[b].buftype == '' and not vim.bo[b].readonly and vim.bo[b].modifiable
end
-- Write the pane's text. Returns '' or what went wrong.
-- After a save: is what reached the disk what the editor holds? Read back and compared, line for line.
function ForgeReadBack(b)
  local enc = vim.bo[b].fileencoding
  if (enc ~= '' and enc ~= 'utf-8') or vim.bo[b].binary or vim.bo[b].bomb then return true end
  local ok, disk = pcall(vim.fn.readfile, vim.api.nvim_buf_get_name(b), 'b')
  if not ok then return false end
  local lines = vim.api.nvim_buf_get_lines(b, 0, -1, false)
  if disk[#disk] == '' then table.remove(disk) end
  if #disk == 0 and #lines == 1 and lines[1] == '' then return true end
  if #disk ~= #lines then return false end
  local dos = vim.bo[b].fileformat == 'dos'
  for i, l in ipairs(lines) do
    local d = disk[i]
    if dos then d = d:gsub('\r$', '') end
    if d ~= l then return false end
  end
  return true
end
function ForgeWrite()
  local b = own()
  if not b then return 'the text is not loaded' end
  local function w(cmd) return pcall(vim.api.nvim_buf_call, b, function() vim.cmd(cmd) end) end
  ForgeOwnOptions(b)
  -- Nothing typed since the last save: the file is the newer one (a sync may just have changed it), so it is read, not written.
  if not vim.bo[b].modified and vim.fn.filereadable(vim.api.nvim_buf_get_name(b)) == 1 then
    w('silent! checktime ' .. b)
    -- Asked for by hand, it still counts as a save: the app keeps a version and says so.
    if not vim.g.forge_auto then vim.rpcnotify(0, 'forge_saved', false, vim.api.nvim_buf_get_name(b)) end
    return ''
  end
  -- What was typed is written whatever happened to the file meanwhile: Vim never stops to ask.
  -- Every earlier state of the file is in the chapter's history.
  local ok, err = w('silent write!')
  if not ok then return tostring(err) end
  if not ForgeReadBack(b) then
    -- Still to be saved, as far as the editor is concerned: the file is not read over what was typed.
    vim.bo[b].modified = true
    return 'what reached the disk is not what the editor holds'
  end
  return ''
end
function ForgeAutosave()
  local b = own()
  -- Busy with something that cannot be interrupted: the next pause saves.
  if not b or vim.g.forge_busy or vim.fn.getcmdwintype() ~= '' then return end
  if vim.api.nvim_buf_get_name(b) ~= vim.g.forge_file then return end
  if vim.bo[b].modified then
    vim.g.forge_auto = true
    local ok, err = pcall(ForgeWrite)
    vim.g.forge_auto = false
    if not ok or err ~= '' then vim.rpcnotify(0, 'forge_save_failed', tostring(err)) end
  end
end
vim.api.nvim_create_autocmd({ 'InsertLeave', 'FocusLost', 'CursorHold', 'CursorHoldI' }, {
  -- nested, so the write still announces itself (BufWritePost) from inside this event.
  group = group, nested = true, callback = function() ForgeAutosave() end,
})
vim.api.nvim_create_autocmd('BufWritePost', {
  group = group, callback = function(a)
    if a.buf ~= vim.g.forge_buf then return end
    if not ForgeReadBack(a.buf) then
      -- A save typed by hand (:w) is read back too; the app then writes the text itself.
      vim.bo[a.buf].modified = true
      if not vim.g.forge_auto then vim.rpcnotify(0, 'forge_save_failed', 'what reached the disk is not what the editor holds') end
      return
    end
    vim.rpcnotify(0, 'forge_saved', vim.g.forge_auto, vim.api.nvim_buf_get_name(a.buf))
    -- The app says what was saved; Vim's own line would show where the file lives.
    vim.schedule(function() vim.cmd("echo ''") end)
  end,
})
local last_line = 0
vim.api.nvim_create_autocmd({ 'CursorMoved', 'CursorMovedI', 'BufEnter' }, {
  group = group, callback = function()
    if vim.api.nvim_get_current_buf() ~= vim.g.forge_buf then return end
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
  local b = own()
  if b and vim.bo[b].modified then ForgeWrite() end
  vim.rpcnotify(0, 'forge_cmd', 'close')
end, { bang = true })
local function plain(w) return vim.api.nvim_win_get_config(w).relative == '' end
-- Put the pane back to what it is: one window on its own text. Returns '' when
-- it is, 'again' when Vim needs another turn first, or what went wrong.
function ForgeSettle()
  if vim.fn.getcmdwintype() ~= '' then
    pcall(vim.cmd, 'quit')
    return 'again'
  end
  vim.g.forge_busy = true
  local ok, err = pcall(function()
    if #vim.api.nvim_list_tabpages() > 1 then vim.cmd('silent! tabonly!') end
    local b = own()
    local win = vim.api.nvim_get_current_win()
    if not plain(win) then
      for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
        if plain(w) then win = w break end
      end
      vim.api.nvim_set_current_win(win)
    end
    if b and vim.api.nvim_buf_get_name(b) ~= vim.g.forge_file then
      -- :saveas or :file gave the text another name. It keeps its own; the buffer Vim left under that name goes first.
      for _, o in ipairs(vim.api.nvim_list_bufs()) do
        if o ~= b and vim.api.nvim_buf_get_name(o) == vim.g.forge_file then pcall(vim.api.nvim_buf_delete, o, { force = true }) end
      end
      vim.api.nvim_buf_call(b, function() vim.cmd('silent! keepalt file ' .. vim.fn.fnameescape(vim.g.forge_file)) end)
      -- What was typed under the other name is this text's: it is written where it belongs.
      vim.bo[b].modified = true
    end
    if b then ForgeOwnOptions(b) end
    if not b then
      -- The buffer was deleted by hand: the text is read again from where it is kept.
      vim.cmd('silent keepalt edit ' .. vim.fn.fnameescape(vim.g.forge_file))
      b = vim.api.nvim_get_current_buf()
      vim.g.forge_buf = b
    end
    if vim.api.nvim_win_get_buf(win) ~= b then vim.api.nvim_win_set_buf(win, b) end
    for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
      if w ~= win and plain(w) then pcall(vim.api.nvim_win_close, w, true) end
    end
    for _, o in ipairs(vim.api.nvim_list_bufs()) do
      if o ~= b then
        if vim.api.nvim_buf_is_loaded(o) and vim.bo[o].buftype == '' and vim.bo[o].modified then
          -- Something was typed in a buffer that is not this pane's text. It is handed to the app, not dropped.
          local text = table.concat(vim.api.nvim_buf_get_lines(o, 0, -1, false), '\n')
          if text:match('%S') then vim.rpcnotify(0, 'forge_stray', text) end
        end
        pcall(vim.api.nvim_buf_delete, o, { force = true })
      end
    end
  end)
  vim.g.forge_busy = false
  if not ok then return tostring(err) end
  send_text()
  return ''
end
-- Anything that opens a window, a tab, another file or the command-line window is undone at once.
function ForgeGuard()
  if vim.g.forge_busy then return end
  if vim.fn.getcmdwintype() ~= '' then
    pcall(vim.cmd, 'quit')
    vim.rpcnotify(0, 'forge_say', 'The command-line window is off here · : and / work as usual')
    return
  end
  local b = own()
  local wins = 0
  for _, t in ipairs(vim.api.nvim_list_tabpages()) do
    for _, w in ipairs(vim.api.nvim_tabpage_list_wins(t)) do
      if plain(w) then wins = wins + 1 end
    end
  end
  local here = plain(vim.api.nvim_get_current_win()) and vim.api.nvim_get_current_buf() or b
  if b and here == b and wins == 1 and vim.api.nvim_buf_get_name(b) == vim.g.forge_file and own_options_ok(b) then return end
  if vim.api.nvim_get_mode().mode == 't' then pcall(vim.cmd, 'stopinsert') end
  local quiet = b and here == b and wins == 1
  if ForgeSettle() == '' and not quiet then
    vim.rpcnotify(0, 'forge_say', 'One text per pane · windows, tabs and other files are off here')
  end
end
vim.api.nvim_create_autocmd({ 'BufEnter', 'WinNew', 'TabNew', 'CmdwinEnter', 'TermOpen', 'BufFilePost', 'BufDelete', 'BufWipeout', 'BufUnload' }, {
  group = group, callback = function() vim.schedule(ForgeGuard) end,
})
vim.api.nvim_create_autocmd('OptionSet', {
  group = group, pattern = { 'buftype', 'readonly', 'modifiable' }, callback = function() vim.schedule(ForgeGuard) end,
})
-- Show another text in this pane, having saved the one that was here.
function ForgeOpen(path)
  vim.g.forge_busy = true
  local ok, err = pcall(function()
    local b = own()
    if b and vim.bo[b].modified then
      local e = ForgeWrite()
      if e ~= '' then error(e, 0) end
    end
    vim.cmd('silent keepalt edit ' .. vim.fn.fnameescape(path))
    vim.g.forge_buf = vim.api.nvim_get_current_buf()
    vim.g.forge_file = vim.api.nvim_buf_get_name(0)
    for _, o in ipairs(vim.api.nvim_list_bufs()) do
      if o ~= vim.g.forge_buf then pcall(vim.api.nvim_buf_delete, o, { force = true }) end
    end
  end)
  vim.g.forge_busy = false
  if not ok then return tostring(err) end
  if vim.fn.resolve(vim.g.forge_file) ~= vim.fn.resolve(vim.fn.fnamemodify(path, ':p')) then return 'another text is showing' end
  last_line = vim.api.nvim_win_get_cursor(0)[1]
  vim.rpcnotify(0, 'forge_cursor', last_line)
  send_text()
  return ''
end
function ForgeText()
  local b = own()
  if not b then error('the text is not loaded', 0) end
  return table.concat(vim.api.nvim_buf_get_lines(b, 0, -1, false), '\n')
end
function ForgeSet(lines)
  local b = own()
  if not b then error('the text is not loaded', 0) end
  if not vim.bo[b].modifiable then vim.bo[b].modifiable = true end
  vim.api.nvim_buf_set_lines(b, 0, -1, false, lines)
end
-- The file on disk is the truth again (after the app wrote it itself).
function ForgeReread()
  local b = own()
  if b then pcall(vim.api.nvim_buf_call, b, function() vim.cmd('silent! edit!') end) end
end
-- What this pane is showing, for the app's own checks.
function ForgeProbe()
  local b = own()
  local wins, tabs = 0, vim.api.nvim_list_tabpages()
  for _, t in ipairs(tabs) do
    for _, w in ipairs(vim.api.nvim_tabpage_list_wins(t)) do
      if plain(w) then wins = wins + 1 end
    end
  end
  local cur = vim.api.nvim_get_current_buf()
  return {
    file = vim.g.forge_file, own = b ~= nil, current = cur == b, name = vim.api.nvim_buf_get_name(cur),
    buftype = vim.bo[cur].buftype, wins = wins, tabs = #tabs, bufs = #vim.api.nvim_list_bufs(),
    mode = vim.api.nvim_get_mode().mode, cmdwin = vim.fn.getcmdwintype(), modified = b ~= nil and vim.bo[b].modified,
    text = b and table.concat(vim.api.nvim_buf_get_lines(b, 0, -1, false), '\n') or '',
  }
end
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
  -- Every other way of leaving by habit means the same two things: close, or save and close.
  for _, name in ipairs({ 'qa', 'qall', 'quita', 'quitall', 'clo', 'close', 'cq', 'cquit' }) do ex(name, 'Forge close') end
  for _, name in ipairs({ 'wqa', 'wqall', 'xa', 'xall', 'xit', 'exi', 'exit' }) do ex(name, 'ForgeWq') end
  ex('h', 'Forge help')
  vim.keymap.set('n', 'ZZ', '<Cmd>ForgeWq<CR>', { silent = true })
  vim.keymap.set('n', 'ZQ', '<Cmd>Forge close<CR>', { silent = true })
  for _, name in ipairs({ 'next', 'drill', 'review', 'submit', 'hint', 'skip', 'done', 'wip', 'study', 'text', 'mastery',
                          'paste', 'card', 'vet', 'send', 'today', 'goals', 'home', 'focus', 'export', 'sync', 'new', 'help', 'confusions', 'resolve', 'park', 'reopen', 'todo' }) do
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
  -- Gone between the look and the read (a sync is replacing it): the next apply picks it up.
  if ok or tostring(err):find('E484') then return '' end
  -- "line 12: E492: Not an editor command: ..." without the file's location.
  local text = tostring(err):gsub('^.-,%s*(line %d+)', '%1'):gsub('Vim:', ''):gsub('Vim%(.-%):', '')
  return text
end
send_text()
"#;

/// The learner's Vim settings for the app's editors: kept with the study data,
/// so they sync, and apart from their own Neovim config.
pub fn vimrc_path() -> PathBuf {
    forge_core::vimrc::path(&forge_core::config::Workspace::default_root())
}

/// Where they were kept before they synced: this computer's alone.
fn own_vimrc() -> PathBuf {
    forge_core::config::Local::dir().join("vimrc")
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

/// The starter text, of this version or an earlier one, with nothing of the learner's in it.
pub fn starter_vimrc(t: &str) -> bool {
    t.trim() == DEFAULT_VIMRC.trim()
        || t.starts_with("\" Mr. Forge Fire editor config") && !t.contains("inoremap")
        || t.contains("\" inoremap jk <Esc>\n\" App commands") && t.contains("autocmd InsertLeave,FocusLost * silent! update")
}

/// Make sure there are settings to open: this computer's earlier ones if it had any, else the starter.
pub fn ensure_vimrc() -> PathBuf {
    let path = vimrc_path();
    // A starter written by an earlier version and never edited is replaced.
    if std::fs::read_to_string(&path).is_ok_and(|t| starter_vimrc(&t) && t.trim() != DEFAULT_VIMRC.trim()) {
        let _ = forge_core::safe::write_atomic(&path, DEFAULT_VIMRC);
    }
    forge_core::vimrc::ensure(&forge_core::config::Workspace::default_root(), &own_vimrc(), DEFAULT_VIMRC, starter_vimrc)
}

/// Start an editor on `file` and attach a `cols` x `rows` grid UI.
/// The Neovim shipped with the app, else the one on PATH.
fn editor_binary() -> std::path::PathBuf {
    // The Linux tarball keeps `nvim/` beside the binary; the macOS `.app` keeps
    // it in `Contents/Resources/nvim` (the binary is in `Contents/MacOS`).
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) {
        for bundled in [dir.join("nvim/bin/nvim"), dir.join("../Resources/nvim/bin/nvim"), dir.join("nvim/bin/nvim.exe")] {
            if bundled.exists() {
                return bundled;
            }
        }
    }
    "nvim".into()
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
    let alive = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let gone = alive.clone();
    tokio::spawn(async move {
        let _ = io.await;
        gone.store(false, std::sync::atomic::Ordering::SeqCst);
        drop(child);
        let _ = tx.send(NvimEvent::Exited);
    });

    let mut opts = UiAttachOptions::new();
    opts.set_rgb(true).set_linegrid_external(true);
    nvim.ui_attach(cols, rows, &opts).await.map_err(|e| anyhow!("ui_attach: {e}"))?;
    nvim.exec_lua(SETUP_LUA, vec![]).await.map_err(|e| anyhow!("setup: {e}"))?;
    let client = NvimClient { nvim, file: std::sync::Arc::new(std::sync::Mutex::new(file.to_path_buf())), alive };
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
        // An editor that has already gone has nothing to apply.
        let said = self.lua("return ForgeVimrc(...)", vec![Value::from(path)]).await.ok()?;
        said.as_str().filter(|s| !s.is_empty()).map(str::to_string)
    }

    /// Still running, and its pane still there.
    pub fn alive(&self) -> bool {
        self.alive.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Its pane is going away: from now on the app works on the file itself.
    pub fn retire(&self) {
        self.alive.store(false, std::sync::atomic::Ordering::SeqCst);
    }

    /// The file this pane is showing now.
    pub fn file(&self) -> PathBuf {
        self.file.lock().map_or_default(|f| f.clone())
    }

    /// The editor's mode, asked in a way that is answered even while it waits at a prompt.
    async fn mode(&self) -> Result<(String, bool)> {
        let mode = tokio::time::timeout(WAIT, self.nvim.get_mode()).await.map_err(|_| anyhow!("the editor does not answer"))?.map_err(|e| anyhow!("{e}"))?;
        let get = |k: &str| mode.iter().find(|(name, _)| name.as_str() == Some(k)).map(|(_, v)| v.clone());
        Ok((get("mode").and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(), get("blocking").and_then(|v| v.as_bool()).unwrap_or(false)))
    }

    /// Leave the states in which Vim would not carry out what the app asks: a
    /// "press ENTER" prompt, a half-typed `:` or `/` line, a terminal. Typing
    /// modes (insert, visual, replace) are left as they are.
    async fn ready(&self) -> Result<()> {
        for _ in 0..8 {
            let (name, blocking) = self.mode().await?;
            if !(blocking || name.starts_with('c') || name.starts_with('r') || name.starts_with('t') || name.starts_with('!')) {
                return Ok(());
            }
            let _ = self.nvim.input("<C-\\><C-n>").await;
            if blocking {
                let _ = self.nvim.input("<Esc>").await;
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
        Err(anyhow!("the editor is busy"))
    }

    /// Put the pane back to one window on its own text, whatever was opened in
    /// it: the command-line window, help, a split, a tab, a terminal, another file.
    async fn settle(&self) -> Result<()> {
        let mut last = String::from("the editor is busy");
        for _ in 0..8 {
            self.ready().await?;
            match self.raw_lua("return ForgeSettle()", vec![]).await {
                Ok(v) if v.as_str() == Some("") => return Ok(()),
                Ok(v) if v.as_str() == Some("again") => {}
                Ok(v) => last = v.as_str().unwrap_or("the editor is busy").to_string(),
                Err(e) => last = e.to_string(),
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
        Err(anyhow!("{last}"))
    }

    /// Put text in the buffer without saving it (unsaved work brought back after a crash).
    pub async fn restore_unsaved(&self, text: &str) -> Result<()> {
        let lines: Vec<Value> = text.trim_end_matches('\n').split('\n').map(Value::from).collect();
        self.lua("ForgeSet(...)", vec![Value::from(lines)]).await.map(|_| ())
    }

    /// Save the way autosave does: quietly, and marked as not asked for.
    /// A key Vim is still waiting to complete (`g`, `"`, a "press ENTER" prompt) is given up first:
    /// whoever asks for this is acting somewhere else, and must not wait for it.
    pub async fn autosave(&self) {
        for _ in 0..4 {
            match self.mode().await {
                Ok((_, true)) => {
                    let _ = self.nvim.input("<C-\\><C-n><Esc>").await;
                    tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                }
                Ok(_) => break,
                Err(_) => return,
            }
        }
        let _ = self.raw_lua("ForgeAutosave()", vec![]).await;
    }

    /// The same on a timer: an editor in the middle of a key is left alone until the next time.
    pub async fn autosave_idle(&self) {
        if let Ok((_, false)) = self.mode().await {
            let _ = self.raw_lua("ForgeAutosave()", vec![]).await;
        }
    }

    /// Full text of the pane (what is on screen, saved or not).
    pub async fn text(&self) -> Result<String> {
        let v = self.lua("return ForgeText()", vec![]).await?;
        v.as_str().map(str::to_string).ok_or_else(|| anyhow!("the editor gave no text"))
    }

    /// Replace the whole text and write it to disk. Undo history is kept.
    pub async fn set_text(&self, text: &str) -> Result<()> {
        let _ = self.settle().await;
        let lines: Vec<Value> = text.trim_end_matches('\n').split('\n').map(Value::from).collect();
        self.lua("ForgeSet(...)", vec![Value::from(lines)]).await?;
        self.write().await
    }

    pub async fn save(&self) -> Result<()> {
        self.save_checked().await
    }

    /// Save, and say so if it did not work.
    pub async fn save_checked(&self) -> Result<()> {
        let _ = self.settle().await;
        self.write().await
    }

    /// Write the pane's text. If the editor cannot, the app writes it itself:
    /// no state of the editor stands between what was typed and the disk.
    async fn write(&self) -> Result<()> {
        let problem = match self.lua("return ForgeWrite()", vec![]).await {
            Ok(v) if v.as_str() == Some("") => return Ok(()),
            Ok(v) => v.as_str().unwrap_or("the editor could not save").to_string(),
            Err(e) => e.to_string(),
        };
        let file = self.file();
        if let Ok(text) = self.text().await {
            let want = format!("{text}\n");
            if !file.as_os_str().is_empty() && forge_core::safe::write_atomic(&file, &want).is_ok() {
                // Read back here too: only text that is really on the disk counts as saved.
                if std::fs::read_to_string(&file).ok().as_deref() != Some(want.as_str()) {
                    return Err(anyhow!("what reached the disk is not what the editor holds"));
                }
                let _ = self.lua("ForgeReread()", vec![]).await;
                return Ok(());
            }
        }
        Err(anyhow!("{problem}"))
    }

    /// Show another file in this pane, having saved the current one.
    pub async fn open_checked(&self, file: &Path) -> Result<()> {
        self.settle().await?;
        let said = self.lua("return ForgeOpen(...)", vec![Value::from(file.to_string_lossy().to_string())]).await?;
        match said.as_str() {
            Some("") => {
                if let Ok(mut now) = self.file.lock() {
                    *now = file.to_path_buf();
                }
                Ok(())
            }
            other => Err(anyhow!("{}", other.unwrap_or("the editor could not open it"))),
        }
    }

    /// Pick up a file that was changed on disk by the app.
    pub async fn reload(&self) -> Result<()> {
        self.command("silent! checktime").await
    }

    /// What the pane is showing: its file, windows, mode and text.
    #[cfg(debug_assertions)]
    pub async fn probe(&self) -> Option<serde_json::Value> {
        let (_, blocking) = self.mode().await.ok()?;
        if blocking {
            return Some(serde_json::json!({ "blocking": true }));
        }
        serde_json::to_value(self.raw_lua("return ForgeProbe()", vec![]).await.ok()?).ok()
    }

    pub async fn command(&self, cmd: &str) -> Result<()> {
        let _ = self.ready().await;
        tokio::time::timeout(WAIT, self.nvim.command(cmd)).await.map_err(|_| anyhow!("the editor does not answer"))?.map_err(|e| anyhow!("{e}"))
    }

    /// Run Lua in the editor, e.g. to set diagnostics.
    pub async fn lua(&self, code: &str, args: Vec<Value>) -> Result<Value> {
        let _ = self.ready().await;
        self.raw_lua(code, args).await
    }

    /// Run Lua without touching the editor's mode first.
    async fn raw_lua(&self, code: &str, args: Vec<Value>) -> Result<Value> {
        tokio::time::timeout(WAIT, self.nvim.exec_lua(code, args)).await.map_err(|_| anyhow!("the editor does not answer"))?.map_err(|e| anyhow!("{e}"))
    }
}

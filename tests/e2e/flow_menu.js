// Every item of every right-click menu in the chapters view, each change by slash
// command as well, and every refusal. Each step is on record with the tree as shown.
window.forgeFlow(async ({ wait, $, shot, key, alt, keys, prompt, mouse, pick, name, homeRows }) => {
  const home = async () => { alt("0"); for (let i = 0; i < 60 && (document.activeElement || {}).id !== "side-home"; i++) await wait(25); await wait(300); };
  // Right-click the row named `text` (of a kind, if given) and choose the item that starts with `item`.
  const menu = async (text, item, kind) => {
    await home();
    const row = homeRows().find((r) => r.name.includes(text) && (kind === "continue" ? r.cls.includes("continue") : !r.cls.includes("continue") && (!kind || r.cls.includes(kind))));
    if (!row) return false;
    const b = row.el.getBoundingClientRect();
    mouse(row.el, "contextmenu", b.left + 40, b.top + 8, { button: 2 });
    await wait(400);
    const it = [...document.querySelectorAll(".menu .item")].find((i) => i.innerText.replace(/\s+/g, " ").trim().startsWith(item));
    if (!it) { key("Escape"); return false; }
    it.click();
    await wait(500);
    return true;
  };
  const step = async (label, ok) => { await wait(300); await shot(label, { did: ok !== false }); };

  await wait(600);
  await home();
  key("B");
  await name("Menu Book");
  await step("m-book");

  // A book's menu.
  await step("m-new-section", (await menu("Menu Book", "New section", "book")) && (await name("Part A")));
  await step("m-new-book", (await menu("Menu Book", "New book", "book")) && (await name("Menu Shelf")));
  await step("m-new-chapter", (await menu("Part A", "New chapter here", "shelf")) && (await name("Menu Chapter", 2500)));
  await keys("What does the menu chapter ask?");
  key("Escape");
  await keys(":let @+ = 'The menu chapter has a text.'");
  key("Enter");
  await wait(300);
  await prompt("/paste", 1200);
  await prompt("/done", 1200);
  await step("m-chapter-done");

  // A chapter's menu.
  await step("m-chapter-rename", (await menu("Menu Chapter", "Rename", "leaf")) && (await name("Menu Chapter Two", 1500)));
  let ok = await menu("Menu Chapter Two", "Move", "leaf");
  await pick("Menu Shelf", "book");
  key("Enter");
  await wait(1200);
  await step("m-chapter-move", ok);
  await step("m-chapter-quiz", await menu("Menu Chapter Two", "Quiz", "leaf"));
  await wait(900);
  await shot("m-chapter-quiz-asked");
  await prompt("/skip", 600);
  await home();
  await step("m-chapter-edit", (await pick("Menu Chapter Two", "leaf")) && (key("e"), true));
  await wait(900);
  await shot("m-chapter-editing");
  await prompt("/study", 600);
  await step("m-chapter-open", await menu("Menu Chapter Two", "Open", "leaf"));
  await wait(900);
  await shot("m-chapter-opened");
  ok = (await menu("Menu Chapter Two", "New chapter here", "leaf")) && (await name("Menu Sibling", 2500));
  await keys("What does the sibling ask?");
  key("Escape");
  await step("m-chapter-sibling", ok);

  // A section's menu: rename, move with what is in it, quiz, delete when empty.
  await step("m-section-chapter", (await menu("Part A", "New chapter here", "shelf")) && (await name("Menu Inner", 2500)));
  await keys("What does the inner chapter ask?");
  key("Escape");
  await step("m-section-rename", (await menu("Part A", "Rename", "shelf")) && (await name("Part B", 1500)));
  ok = await menu("Part B", "Move", "shelf");
  await pick("Menu Shelf", "book");
  key("Enter");
  await wait(1200);
  await step("m-section-move", ok);
  await step("m-section-quiz", await menu("Part B", "Quiz", "shelf"));
  await wait(900);
  await shot("m-section-quiz-asked");
  await prompt("/skip", 600);
  await step("m-section-delete-full", await menu("Part B", "Delete", "shelf"));
  await step("m-section-new-section", (await menu("Part B", "New section", "shelf")) && (await name("Deep")));
  await step("m-section-delete-empty", await menu("Deep", "Delete", "shelf"));
  await step("m-book-delete-full", await menu("Menu Shelf", "Delete", "book"));
  await step("m-book-delete-empty", await menu("Menu Book", "Delete", "book"));
  await home();
  key("u");
  await step("m-book-back");

  // The row of the chapter you were in: its menu does the same.
  await prompt("/open menu-sibling", 1000);
  await step("m-continue-rename", (await menu("Menu Sibling", "Rename", "continue")) && (await name("Menu Sibling Two", 1500)));
  ok = await menu("Menu Sibling Two", "Move", "continue");
  await pick("Menu Book", "book");
  key("Enter");
  await wait(1200);
  await step("m-continue-move", ok);
  ok = await menu("Menu Sibling Two", "Delete", "continue");
  await shot("m-continue-delete-ask");
  key("y");
  await wait(1200);
  await step("m-continue-delete", ok);
  await prompt("/removed", 700);
  await shot("m-removed-list");
  await prompt("/removed 1", 1500);
  await home();
  await step("m-restored");

  // The same changes by command.
  await prompt("/open menu-sibling", 1000);
  await prompt("/book Command Book", 900);
  await prompt("/section Command Book::First", 900);
  await prompt("/move Command Book::First", 1200);
  await prompt("/rename Command Sibling", 1200);
  await home();
  await step("c-made");
  await prompt("/section Second", 900);
  await home();
  await step("c-section-beside");
  await prompt("/delete", 600);
  await prompt("/delete yes", 1200);
  await home();
  await step("c-deleted");
  await prompt("/removed 1", 1500);
  await home();
  await step("c-restored");

  // Refusals: each says why, and changes nothing.
  const refuse = async (label, act) => { await home(); const before = JSON.stringify(homeRows().map((r) => r.name + "@" + r.depth)); await act(); await wait(500); await home(); await shot(label, { same: before === JSON.stringify(homeRows().map((r) => r.name + "@" + r.depth)) }); };
  await refuse("r-book-twice", async () => { key("B"); await name("menu book"); });
  await refuse("r-bad-name", async () => { key("B"); await name("Bad::Name"); });
  await refuse("r-empty-name", async () => { key("B"); await name("   "); key("Escape"); });
  await refuse("r-book-twice-cmd", async () => { await prompt("/book MENU BOOK", 800); });
  await refuse("r-section-nowhere", async () => { await prompt("/section Nowhere::Part", 800); });
  await refuse("r-move-nowhere", async () => { await prompt("/move Nowhere", 800); });
  await refuse("r-into-itself", async () => { await pick("Menu Shelf", "book"); key("m"); await wait(300); await pick("Part B", "shelf"); key("Enter"); });
  await refuse("r-book-not-empty", async () => { await pick("Menu Shelf", "book"); key("d"); });
  await refuse("r-rename-clash", async () => { await pick("Command Book", "book"); key("r"); await name("Menu Shelf"); });
  await refuse("r-move-cancel", async () => { await pick("Part B", "shelf"); key("m"); await wait(300); key("j"); key("Escape"); });
  await refuse("r-delete-kept", async () => { await pick("Menu Inner", "leaf"); key("d"); await wait(300); key("n"); });
  // A deleted chapter keeps its name: a new one cannot quietly take it.
  await prompt("/open menu-inner", 1000);
  await prompt("/delete yes", 1200);
  await prompt("/new Menu Inner", 1200);
  await home();
  await shot("r-deleted-name");
  await prompt("/removed 1", 1500);
  await prompt("/verify", 2500);
  await shot("m-end");
});

// Books, sections and chapters: made, quizzed, renamed, moved by key and by mouse, deleted and brought back.
window.forgeFlow(async ({ wait, $, snap, key, alt, keys, prompt, mouse, pick, name, drag, tree, homeRows }) => {
  const menuOn = async (text) => {
    const row = homeRows().find((r) => r.name.includes(text) && r.item);
    const b = row.el.getBoundingClientRect();
    mouse(row.el, "contextmenu", b.left + 40, b.top + 8, { button: 2 });
    await wait(400);
  };
  const home = async () => { alt("0"); await wait(700); };
  await wait(600);
  snap("t-start");

  // A book, a section in it, a chapter in the section.
  key("B");
  await name("Test Book");
  snap("t-book");
  key("B");
  await name("test book");
  snap("t-book-twice");
  await pick("Test Book", "book");
  key("s");
  await name("Part One");
  snap("t-section");
  await pick("Part One", "shelf");
  key("a");
  await name("Tree Chapter One", 2500);
  snap("t-chapter");
  // Its topic and its text, then finished.
  await keys("What is a tree made of?");
  key("Escape");
  await keys(":let @+ = 'A tree is made of books, sections and chapters.'");
  key("Enter");
  await keys(":w");
  key("Enter");
  await wait(500);
  await prompt("/paste", 1500);
  await prompt("/done", 1200);
  snap("t-done");

  // Home: the chapter you were in is first. The book can be quizzed.
  await home();
  snap("t-home");
  await pick("Test Book", "book");
  key("q");
  await wait(1500);
  snap("t-quiz");
  await keys("iBooks, sections and chapters.");
  key("Escape");
  alt("Enter");
  await wait(600);
  key("3");
  await wait(600);
  key("3");
  await wait(800);
  snap("t-graded");

  // A book that holds something cannot be deleted.
  await home();
  await pick("Test Book", "book");
  key("d");
  await wait(700);
  snap("t-book-not-empty");

  // Rename the section: the chapter in it follows, on disk too (it is the open chapter).
  await pick("Part One", "shelf");
  key("r");
  await name("Part 1", 1500);
  snap("t-section-renamed");

  // Move by key: m, choose where, Enter. u takes it back.
  await pick("Tree Chapter One", "leaf");
  key("m");
  await wait(300);
  snap("t-carrying");
  await pick("Test Book", "book");
  key("Enter");
  await wait(1200);
  snap("t-moved");
  key("u");
  await wait(1200);
  snap("t-undone");

  // Drag with the mouse: a section from another book, with what is in it, into this one.
  const marks = await drag("MSP430", "Part 1", 0.5);
  window.forgeReport({ step: "t-drag-marks", marks });
  snap("t-dragged-in");
  // And a chapter from elsewhere.
  await drag("03 Input Output", "Part 1", 0.5);
  snap("t-dragged-chapter");
  // Drag between rows to order: the last chapter goes above the one before it.
  await drag("Tree Chapter One", "03 Input Output", 0.2);
  snap("t-reordered");
  // Alt+j moves the selected row down one.
  await pick("Tree Chapter One", "leaf");
  key("j", { altKey: true });
  await wait(1200);
  snap("t-nudged");
  // A drop that makes no sense is refused: a book into its own section, a chapter beside the books.
  await drag("Test Book", "Part 1", 0.5);
  snap("t-drop-refused");
  // Dropped outside the list: nothing happens.
  const row = homeRows().find((r) => r.name.includes("Tree Chapter One") && r.item);
  const b = row.el.getBoundingClientRect();
  mouse(row.el, "mousedown", b.left + 60, b.top + 8);
  mouse(document.body, "mousemove", 5, 5);
  mouse(document.body, "mouseup", 5, 5);
  await wait(600);
  snap("t-drop-outside");

  // Right-click: a menu for the row, each item with its key.
  await menuOn("Test Book");
  snap("t-menu-book");
  key("Escape");
  await wait(300);
  await menuOn("Tree Chapter One");
  snap("t-menu-chapter");
  [...document.querySelectorAll(".menu .item")].find((i) => i.innerText.includes("Rename")).click();
  await name("Tree Chapter Renamed", 1500);
  snap("t-chapter-renamed");

  // Delete asks once; any key but y keeps it.
  await pick("Tree Chapter Renamed", "leaf");
  key("d");
  await wait(1500);
  snap("t-delete-ask");
  // No question was asked: one key takes it back.
  key("u");
  await wait(1500);
  snap("t-delete-kept");
  await pick("Tree Chapter Renamed", "leaf");
  key("d");
  await wait(1500);
  snap("t-deleted");
  // Its name is still taken, by the removed chapter.
  await pick("Part 1", "shelf");
  key("a");
  await name("Tree Chapter One", 1200);
  snap("t-name-taken");
  await prompt("/drill Test Book::Part 1", 1200);
  snap("t-drill-after-delete");
  await prompt("/skip", 500);
  await prompt("/removed", 800);
  snap("t-removed-list");
  await prompt("/removed 1", 1500);
  await home();
  snap("t-restored");

  // Continue: open it, leave, and one Enter on Home picks it up at its next topic.
  await pick("Tree Chapter Renamed", "leaf");
  key("Enter");
  await wait(1500);
  await home();
  snap("t-continue-row");
  key("Enter");
  await wait(1500);
  snap("t-continued");
  await prompt("/skip", 500);

  // The same from the prompt.
  await prompt("/delete", 1500);
  snap("t-delete-cmd");
  await prompt("/undo", 2000);
  snap("t-delete-cmd-undone");
  await prompt("/move Test Book", 1500);
  await prompt("/rename Tree Chapter Final", 1500);
  await prompt("/section Wing", 1200);
  await prompt("/book Shelf Two", 1200);
  await home();
  snap("t-commands");
  // An empty book goes; one key takes that back.
  await pick("Shelf Two", "book");
  key("d");
  await wait(900);
  snap("t-empty-book-gone");
  // A chapter just made is shown first in the list, as the one to continue. Rename, move and delete work on that row too.
  const top = async () => { await home(); for (let i = 0; i < 90; i++) { key("k"); await wait(15); } await wait(200); };
  await home();
  key("n");
  await name("test", 2500);
  await keys("A topic of the test chapter?");
  key("Escape");
  await wait(400);
  await top();
  snap("t-test-made");
  key("r");
  await name("test two", 1500);
  await top();
  snap("t-continue-renamed");
  key("m");
  await wait(400);
  await pick("Test Book", "book");
  key("Enter");
  await wait(1200);
  await top();
  snap("t-continue-moved");
  key("d");
  await wait(1500);
  snap("t-continue-delete-ask");
  snap("t-continue-deleted");
  // A key with nothing to act on says so.
  await pick("Unfiled");
  key("d");
  await wait(400);
  snap("t-nothing-to-delete");
  await prompt("/remote " + window.FORGE_E2E_REMOTE, 5000);
  snap("t-synced");
});

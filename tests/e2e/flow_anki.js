// Anki, one card at a time with the tutor: answer a topic, start its card, let the tutor
// word it from that answer, hear what the tutor makes of it, vet it, send it, sync. Then a
// sentence with gaps, sent as a cloze. Then what keeps lapsing in Anki, asked here again.
window.forgeFlow(async ({ wait, snap, key, alt, keys, prompt, type, $ }) => {
  const press = (k) => { const el = $("#prompt"); el.focus(); el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true })); };
  const bar = () => (document.querySelector(".bar") || {}).textContent || "";
  const settle = async (grade) => {
    if (document.querySelector(".bar.grades")) await prompt(grade, 2500);
    if (bar().includes("Follow-up")) await prompt("/skip", 2500);
  };
  await wait(600);
  alt("q");
  await wait(300);

  // A topic answered: its card can be worded from what was said.
  await prompt("/drill", 2500);
  snap("ak-asked");
  await keys("iAKANSWER1 the gate voltage decides whether current flows.");
  key("Escape"); await wait(200);
  alt("Enter");
  await wait(600);
  await prompt("3", 3000);
  await settle("3");
  await wait(600);
  snap("ak-answered");

  // The card starts from that topic, in the deck of its chapter's book.
  await prompt("/card", 2200);
  snap("ak-card");
  await prompt("/card suggest", 3000);
  snap("ak-suggested");
  key("Enter");
  await wait(1400);
  snap("ak-taken");
  // What the tutor makes of the card as it stands: words, nothing rewritten.
  await prompt("/card review", 3000);
  snap("ak-reviewed");
  await prompt("/send", 1500);
  snap("ak-unvetted");
  await prompt("/vet this", 1500);
  snap("ak-vetted");
  await prompt("/send", 3000);
  snap("ak-sent");
  await prompt("/send", 1500);
  snap("ak-sent-again");

  // The next card, a sentence with gaps. No Back is needed.
  await prompt("/card", 2200);
  await keys("ccThe gate decides whether {{c1::current}} flows, by its {{c2::voltage::what the gate has}}.");
  key("Escape");
  await wait(1200);
  snap("ak-cloze");
  await prompt("/vet this", 1500);
  snap("ak-cloze-vetted");
  await prompt("/send", 3000);
  snap("ak-cloze-sent");

  // A gap left open is said, and is not sent.
  await prompt("/card", 2200);
  await keys("ccThe source is where {{c1::carriers");
  key("Escape");
  await wait(1200);
  snap("ak-cloze-broken");
  await prompt("/vet this", 1500);
  snap("ak-cloze-broken-vet");
  // Markup of its own is not sent either.
  await prompt("/card", 2200);
  await keys("ccWhere do the carriers come from? <b>bold</b>");
  key("Escape");
  await keys("GoThe source.");
  key("Escape");
  await wait(1200);
  await prompt("/vet this", 1500);
  snap("ak-html");

  // Sync by one command; the words the prompt offers.
  await prompt("/anki sync", 1500);
  snap("ak-sync");
  type("/anki ");
  await wait(300);
  press("Tab");
  await wait(400);
  snap("ak-tab-anki");
  press("Escape");
  type("");
  type("/card ");
  await wait(300);
  press("Tab");
  await wait(400);
  snap("ak-tab-card");
  press("Escape");
  type("");

  // What keeps lapsing in Anki is asked here again: the topic that card came from.
  await prompt("/anki status", 2000);
  snap("ak-status");
  await prompt("/anki drill", 3000);
  snap("ak-drill");
  alt("2"); await wait(400);
  await keys("iAKANSWER2 it conducts only partly.");
  key("Escape"); await wait(200);
  await prompt("/next", 3000);
  snap("ak-drill-handed");
  await prompt("3", 3000);
  await settle("3");
  await wait(1500);
  snap("ak-drill-done");
  await prompt("/anki drill", 2500);
  snap("ak-drill-again");
  await prompt("/stop", 1200);
  snap("ak-end");
});

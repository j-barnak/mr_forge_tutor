# Learning research for the study app

Review date: 2026-12-20. Scope: what the learning-science, scheduler and AI-tutor evidence says the app should do.

## Summary

1. Recall is the engine. Free recall beats cued recall beats recognition, and repeated recall only pays when it is spaced: three recalls in one sitting add nothing over one.
2. Elaboration works when the learner generates it and when it comes after a recall attempt. Examples supplied by the tutor did not improve comprehension in the one direct test.
3. Grade recall and elaboration separately. Only the recall grade should drive FSRS; the elaboration grade should drive the next question and the tracker.
4. The planned `/drill goals` rule (all cards passed today and on 2+ days) is weaker than the evidence on one side and stricter on the other. Use 3 distinct days over at least 7 days and drop "all today".
5. Desired retention 0.95 is above Anki's default of 0.90 and costs the most per review in an app where an answer is typed prose. Default to 0.90, with 0.95 as a per-tag choice.
6. FSRS-7 shipped in the `fsrs` Rust crate on 2026-11-10. Anki 26.11 is still on FSRS-6. Put the scheduler behind a trait and log raw reviews so the model can be swapped.
7. Mapping a "partial" answer to FSRS Hard records a successful recall. That is a scheduling bug inherited from BookDojo.
8. AI tutors hurt when help is on demand and answer-shaped, and are neutral or helpful when the learner attempts first and help is delayed or rationed. Enforce this in the UI, not only in the prompt.
9. Interleaving helps discrimination between confusable things. Across unrelated chapters it is mostly spacing; say so and add contrast questions between sibling tags.
10. Track true retention, calibration gap, recall and elaboration counts, and spaced-success days. Show days studied per week instead of an unbroken streak.

## 0. How to read this

Evidence labels used on every finding:

- **[meta]** meta-analysis or systematic review.
- **[replicated]** several independent studies agree.
- **[single]** one study, or one research group.
- **[opinion]** practitioner or maintainer guidance without a controlled test.
- **[derived]** my inference from the above; not measured.

"Fetched" means I read the source in this session. "Abstract-level" means I saw only an abstract or a search summary of it. Items I could not verify are collected in section 16 and are not used as support for any rule.

Each finding ends with a line starting **So the app should**. Numbers on those lines are defaults I am proposing. Unless the finding itself gives the number, treat it as [derived].

## 1. What the prior BookDojo research already settled

The files in `Sample/BookDojo/research/` are thorough and mostly current. I did not repeat their literature. These conclusions stand, and the app should carry them over unchanged.

- **Dump before cue, per scope; dump delayed at least 10 minutes after reading; re-dump at +1 and +7 days.** Source file: `2026-10-02-recall-structure.md`. Still current; nothing found this session contradicts it. Its own caveat also stands: the order and the "three dumps" number are inferred, not measured.
- **Score dumps by idea units into Stuck / Missing / Wrong, with pointer-only feedback.** Source file: `2026-09-28-retrieval-practice.md`. Still current.
- **A dump never records an FSRS review; one gap gets one FSRS home.** Source file: `2026-10-02-recall-structure.md` section 7.4. Still current, and more important in an app, where double-counting is easy to code by accident.
- **Two schedulers, linked by tags; never write reviews into Anki.** Source file: `2026-09-27-d-anki-integration.md`. Still current. Note its remark that Anki "is moving to FSRS-7": as of Anki 26.11 that has not landed (section 6).
- **Card only what feedback stated; learner vets every card; cap about 40 per chapter.** Source file: `2026-09-27-e-anki-cards.md`. Still current.
- **Per-error micro-reflection plus a delayed retest in a new form.** Source file: `2026-09-28-reflection.md`. Still current.
- **Budgeted daily plan, reviews first, estimates from the learner's own actuals.** Source file: `2026-10-01-daily-todo.md`. Still current, except its "no streak counter" position, which new evidence softens (section 12).
- **Skill-track rules: predict before run, spaced re-solve from a blank directory, worked examples only on novel constructs.** Source file: `2026-10-03-skill-tracks.md`. Still current.

Three proposals from `2026-09-27-a-learning-science.md` were never adopted in the rulebook and the evidence for them has since got stronger: a confidence line on every answer (section 7), mastery on three spaced successes instead of two (section 5), and a default retention of 0.90 (section 5).

## 2. Retrieval practice

### 2.1 Retrieval beats restudy, robustly

**[meta]** Rowland's 2014 meta-analysis put retrieval practice against restudy at g = 0.50, with 81% of comparisons favouring retrieval; later meta-analyses agree. Reported in Karpicke (2025), "Retrieval-based learning", Elsevier reference-work chapter 4.21, fetched: https://learninglab.psych.purdue.edu/downloads/2025/2025_Karpicke_Retrieval_Based_Learning_Review.pdf

**So the app should** have no "review by re-reading" mode at all. The excerpt pane is closed or blurred whenever a question or dump is open, and reopens only after the answer is submitted.

### 2.2 Less cue support during practice gives more learning

**[replicated]** Carpenter and DeLosh (2006), as tabulated in Karpicke (2025): final-test performance averaged 0.39 after initial free recall, 0.33 after cued recall, 0.28 after recognition and 0.34 after restudy. Free recall won despite lower success during practice (69% versus 89% for recognition). Recognition practice did worse than restudy. Same URL as 2.1.

**[single]** Butler and Roediger (2007), in the same chapter: on a short-answer test one month later, an initial multiple-choice test gave no benefit over re-reading the facts; an initial short-answer test did.

**So the app should** offer exactly two answer formats: free-recall dump and typed short answer. No multiple choice, no true/false, no "reveal and self-rate" as the default for prose. Every drill question starts with an empty text box.

### 2.3 Massed repeats are worthless; total spacing is what counts

**[single, large]** Karpicke and Bauernschmidt (2011), described in Karpicke (2025): recalling an item three times in immediate succession gave no benefit over dropping it after one correct recall. Spaced repeats helped, and more total spacing helped more. Expanding, equal and contracting schedules did not differ when total spacing was matched.

**So the app should** count at most one successful recall per card per calendar day toward anything (mastery, tracker, FSRS long-term state). A same-day re-ask after a miss is a relearning step, not evidence. The "expanding intervals" shape is not the active ingredient, so do not add custom interval logic on top of FSRS.

### 2.4 Success and effort must be balanced

**[meta]** Karpicke (2025) summarises Rowland (2014): retrieval effects become more robust as initial retrieval success rises, yet conditions with less support produce more learning when retrieval succeeds. The prior research derived dump scope from this (20 to 40 idea units; split below 30% coverage, widen above 85%).

**So the app should** keep those scope flags and add one more signal: if a card's last five reviews are all passes at predicted retrievability above 0.97, the question is too easy at its current interval; ask it in a harder form (section 3) and leave the interval to FSRS.

### 2.5 Feedback matters most for typed answers

**[replicated, mixed on timing]** Karpicke (2025): results comparing short-answer and multiple-choice practice are "decidedly murky", and feedback "appears critical" for seeing the benefit of short-answer formats. On timing I found no recent meta-analysis; the studies surfaced disagree with each other (section 16).

**So the app should** always follow a graded answer with feedback that locates the truth: the grade, what was missing, and the excerpt paragraph highlighted in the excerpt pane. Show it immediately after submission; there is no evidence strong enough to justify building a delayed-feedback mode.

### 2.6 Retrieval practice is weaker for procedural, mathematical material

**[meta]** Murray, Horner and Göbel (2025), Educational Psychology Review 37, article 75, fetched via ERIC: for mathematics, spaced versus massed practice gave g = 0.28 (27 studies), but testing versus restudy gave g = 0.18 with a confidence interval crossing zero (7 studies). https://eric.ed.gov/?id=EJ1478558

**So the app should** not treat "answer a question about it" as sufficient practice for coding or mathematical procedures. For those, the spaced unit is re-solving a problem (section 11), and the schedule is the part with support.

### 2.7 Pretesting helps only the pretested items

**[meta]** St. Hilaire, Chan and Ahn (2024), "Guessing as a learning intervention: a meta-analytic review of the prequestion effect", Psychonomic Bulletin and Review 31, 411-441, fetched: a moderate effect on the specific prequestioned material (g = 0.54, k = 97) and essentially none on other material from the same text (g = 0.04, k = 91). https://doi.org/10.3758/s13423-023-02353-8

This fits the STUDY.md advice to write MASTERY.md questions before reading. It also sets its limit: prequestions aim attention at their own answers and do nothing for the rest of the chapter.

**So the app should** prompt the learner to write topic questions from the headings before pasting or reading the excerpt, and then rely on the tutor's probes and the free-recall dump to cover what the questions missed. Do not count a pre-reading guess as a review.

### 2.8 Classroom effects are smaller than laboratory effects

**[meta]** Mawson and Kang (2025), Behavioral Sciences 15(6), 771, fetched: distributed versus massed practice in real classrooms, d = 0.54, 95% CI 0.31 to 0.77, 22 reports, with very high heterogeneity (I² about 93%). https://doi.org/10.3390/bs15060771

**So the app should** present its tracker numbers as the learner's own measured retention, not as promises taken from laboratory effect sizes.

## 3. Elaboration

### 3.1 Elaborative interrogation: moderate, and mostly shown on factual outcomes

**[meta]** Donoghue and Hattie (2021), "A meta-analysis of ten learning techniques", Frontiers in Education 6, 581216, fetched: elaborative interrogation d = 0.56 (254 effects), self-explanation d = 0.54 (93 effects), practice testing d = 0.74, distributed practice d = 0.85. Effects for elaborative interrogation were higher when elaborations were precise, self-generated and built on more prior knowledge. Across all ten techniques 93% of outcomes were surface-level, and deep outcomes showed d = 0.26 against 0.60 for surface. https://doi.org/10.3389/feduc.2021.581216

**So the app should** ask "why" and "how" questions only on material the learner has already recalled at least once (prior knowledge exists), and require a specific answer. A "why" answer that restates the fact is graded as no elaboration.

### 3.2 Self-explanation: moderate and reliable

**[meta]** Bisra et al. (2018), Educational Psychology Review 30: g = 0.55 across 69 effect sizes from 64 reports, mostly undergraduates. Confirmed at abstract level this session; first cited in `2026-09-27-a-learning-science.md`. https://doi.org/10.1007/s10648-018-9434-x

**So the app should** attach a one-line self-explanation prompt to every worked example and every corrected error ("in one sentence: why is this step there?"), stored with the review record.

### 3.3 Retrieval is not elaboration in disguise, and beats elaborative study done with the text open

**[replicated]** Karpicke (2025): free-recall practice produced more learning than concept mapping with the text available (Karpicke and Blunt 2011, with replications), and repeated retrieval beat elaborative imagery (Karpicke and Smith 2012). Concept mapping became more effective when done from memory (Blunt and Karpicke 2014).

**So the app should** never offer elaboration with the excerpt visible. Any elaboration prompt is closed-book and is itself a retrieval event.

### 3.4 Elaboration added to retrieval helps comprehension only when self-generated

**[single]** Endres, Carpenter and Renkl (2024), "Constructive retrieval: benefits for learning, motivation, and metacognitive monitoring", Learning and Instruction 94, 101974, abstract fetched: 152 undergraduates; restudy, retrieval, elaboration, or retrieval plus elaboration after a lecture; test one week later. Elaboration raised factual recall and comprehension with or without retrieval. Generating one's own examples during retrieval improved comprehension; reviewing examples supplied by the researchers did not. The retrieval-plus-generation group judged its own knowledge most accurately. https://doi.org/10.1016/j.learninstruc.2024.101974

**[review, abstract-level]** McDaniel (2023), Educational Psychology Review, concludes that elaborative encoding adds to retrieval practice when it comes before retrieval rather than at the same moment. I saw only a search summary of this paper. https://link.springer.com/10.1007/s10648-023-09784-8

These two do not fully agree on timing. What they share is that the learner produces the elaboration and that retrieval is not weakened to make room for it.

**So the app should** run each question as two steps in one turn. Step 1: recall, typed, graded pass or fail. Step 2, only after a pass: one elaboration prompt chosen from why, own example, contrast, or predict. The tutor never supplies an example of its own. Step 2 is skipped after a fail; the learner re-reads the pointed paragraph instead.

### 3.5 What "elaboration" should mean in the tracker

**[derived]** from 3.1 to 3.4. An answer counts as elaborated when it contains at least one of: a cause or mechanism not quoted from the excerpt, an example the excerpt does not contain, a correct contrast with a named neighbouring idea, or a correct prediction for an unseen case.

**So the app should** have the tutor return two fields per answer, `recall: pass|fail` and `elaboration: none|example|why|contrast|predict`, and store both. Rotate the step-2 prompt so that no card gets the same elaboration form twice running.

## 4. Interleaving

### 4.1 It helps discrimination between similar categories, and can hurt elsewhere

**[meta]** Brunmair and Richter (2019), "Similarity matters: a meta-analysis of interleaved learning and its moderators" (PubMed record 31556629; journal name not re-confirmed this session); abstract fetched from the authors' manuscript: overall g = 0.42 (59 studies, 238 effect sizes). Paintings g = 0.67, mathematical tasks g = 0.34, expository texts not significant, word materials g = -0.39 (blocking better). Effects grow when categories resemble each other and when items inside a category differ. https://www.psychologie.uni-wuerzburg.de/fileadmin/06020400/2019/Brunmair_Richter_in_press__2019_META-ANALYSIS_OF_INTERLEAVED_LEARNING.pdf

I found no newer meta-analysis that changes this picture. The prior research cites Rohrer et al. (2020), d = 0.83 for interleaved mathematics practice; I did not re-fetch it.

**So the app should** distinguish two things it currently calls interleaving:

- Mixing unrelated chapters in `/drill all`. This is spacing plus variety. Keep it, but do not expect a discrimination benefit from it.
- Juxtaposing confusable ideas. This is where the measured effect lives. Add it deliberately.

### 4.2 Make contrast explicit

**[derived]** from the discriminative-contrast account in 4.1.

**So the app should**:

- Let the learner mark two topics as "confusable" (a link in MASTERY.md, for example `~D12`), and treat cards sharing a parent tag as candidate pairs.
- In a pooled drill, after one member of a pair is answered, ask the other within the next 3 questions, then ask one contrast question naming both.
- Enforce no two consecutive questions on the same card, and no more than 3 in a row from one chapter (already a BookDojo rule).
- Keep first exposure blocked: the first pass through a new chapter's cards is not mixed with other chapters until each card has been asked once.

### 4.3 Never interleave inside a free-recall dump

**[derived]**, carried from `2026-10-02-recall-structure.md`. A dump is one coherent scope by design.

**So the app should** make the dump pane single-scope, with no card prompts or notifications while its timer runs.

## 5. Spaced repetition, successive relearning and the retention target

### 5.1 Successive relearning needs several spaced sessions

**[replicated]** Rawson and Dunlosky's programme (2011, 2013, 2022 review), summarised in `2026-10-02-recall-structure.md` from sources fetched then: practise to one correct recall in a session, then relearn to one correct recall on about three further days at least a day apart. I found no successive-relearning study from 2024 to 2026 that changes the prescription. The abstract-level results seen this session (Higham et al. 2022 classroom study; Dunlosky et al. 2023 guide) repeat it: multiple relearning sessions, spaced apart.

**So the app should** define a card as "proven" when it has passes on at least 3 distinct calendar days, with at least 7 days between the first and the latest, and no fail since the latest pass.

### 5.2 Same-day success is not evidence

**[single, large]** Section 2.3: massed repeated retrieval added nothing over a single correct recall.

**So the app should** not make "passed today" part of a mastery definition. See section 13 for the consequence for `/drill goals`.

### 5.3 The retention target

**[opinion, maintainer]** Anki manual, Deck Options, fetched: "The default is 90%, which offers a good balance of retention and workload"; workload "increases drastically" as desired retention approaches 100%; above 97% it "can be overwhelming". https://docs.ankiweb.net/deck-options.html

**[opinion, maintainer]** FSRS wiki, "The optimal retention", fetched: the recommended target is the one that minimises workload divided by knowledge, where knowledge is the sum of recall probabilities over cards. The page gives no fixed multiplier for 0.90 versus 0.95. https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-optimal-retention

**[derived]** Two things make 0.95 more expensive here than in Anki. A review is a typed prose answer plus an API call, perhaps 1 to 3 minutes against Anki's seconds. And section 2.4 says retrieval at very high retrievability is low-effort, which is the less productive end of the trade-off.

**So the app should** default desired retention to 0.90, expose it per tag, and suggest 0.95 only for a tag the learner marks as core. Before the learner confirms a change, show the simulated reviews per day for the next 30 days at both values, computed from their own cards.

### 5.4 Backlog first, capped day

**[opinion]** Carried from `2026-10-01-daily-todo.md` (Anki manual guidance). Still current.

**So the app should** order the day as due reviews, then re-dumps, then new material, with a minute budget (default 45) and a visible count of what was deferred.

## 6. FSRS: current state

### 6.1 FSRS-7 exists and is released in the Rust crate

**[fetched, primary]** `fsrs` crate 7.0.0, released 2026-11-10 per docs.rs: adds FSRS-7 support and FSRS-7 optimisation; FSRS-6 and FSRS-7 are "selected from the parameter count"; removes the Burn dependency; fixes an FSRS-6 short-term stability issue for Hard reviews. https://docs.rs/crate/fsrs/7.0.0 and https://github.com/open-spaced-repetition/fsrs-rs/releases

**[fetched, secondary]** A Haskell port's documentation describes the FSRS-7 model: 34 parameters (FSRS-6 has 21), two memory traces per card (a slow and a fast stability), a forgetting curve that mixes two power laws, and continuous intervals so that ten minutes is 10/1440 of a day. I could not confirm these details from an upstream specification page. https://hackage-content.haskell.org/package/haskell-fsrs

**[fetched, primary]** Anki 26.09 updated to FSRS 6.6.2. The 26.11 release notes (9 December) and the 26.12 beta do not mention FSRS-7. https://github.com/ankitects/anki/releases

**So the app should** depend on the `fsrs` crate at 7.x, hide it behind its own `Scheduler` trait, and store parameters as a versioned blob. Ship FSRS-6 default parameters in version 1 so that cards behave like the learner's Anki deck and like the existing BookDojo state, and add FSRS-7 as a setting once Anki adopts it.

### 6.2 FSRS-7's advantage is same-day reviews

**[fetched, primary]** srs-benchmark README (about 10,000 collections). Log loss, lower is better:

| Model | Without same-day reviews | With same-day reviews |
|---|---|---|
| FSRS-7, optimised | 0.3401 | 0.3206 |
| FSRS-7, default parameters | 0.3620 | 0.3399 |
| FSRS-6, optimised | 0.3460 | 0.3842 |
| FSRS-5, optimised | 0.3561 | 0.4565 |

https://github.com/open-spaced-repetition/srs-benchmark

Read plainly: when only day-or-longer intervals are scored, FSRS-7 is a small step over FSRS-6. When same-day reviews are scored too, FSRS-7 with default parameters predicts better than an optimised FSRS-6. This app has a 10-minute relearning step, so it produces same-day reviews.

**So the app should** log every review with a timestamp to the second, the rating, the answer duration, the mode (tutor, drill, goals, self-graded code) and whether a hint was used. Never store only the derived stability and difficulty. With the raw log, moving to FSRS-7 is a replay, not a migration.

### 6.3 Learning steps

**[opinion, maintainer]** Anki manual, fetched: with FSRS, all learning and relearning steps should be shorter than one day; "steps such as 10m or 30m are good"; steps of a day or more are not recommended.

**So the app should** keep one relearning step of 10 minutes, realised as "re-ask in a different form after at least one other question", and no multi-day fixed steps. Intervals of a day or more always come from FSRS.

### 6.4 When to optimise parameters

**[opinion, maintainer]** Anki FSRS FAQ, fetched: since Anki 24.06.3 the optimiser runs with any number of reviews; older versions required about 1,000; optimising once a month is enough, or each time the review count doubles. The manual adds that the optimiser needs "several reviews" and its health check flags fewer than "a few hundred". https://docs.ankiweb.net/faqs/frequently-asked-questions-about-fsrs.md

**[fetched, primary]** `fsrs` crate README: for best results the training set "should contain review histories from many cards"; it states no minimum.

**So the app should** run on default parameters until there are at least 400 logged reviews at intervals of a day or more, spread over at least 100 cards. After that, optimise at most monthly or when the count doubles. Run the optimiser on a background thread and show a before-and-after log loss; keep the old parameters if the new ones are not better on held-out reviews. The 400 and 100 are [derived] from the thresholds above, not a published rule.

### 6.5 Ratings: Hard is a pass

**[opinion, maintainer and community]** Anki FSRS FAQ, fetched: "FSRS may even be more accurate if you only use Again and Good." A long-running Anki forum thread is titled "How to prevent users from misusing Hard?"; the misuse is pressing Hard after failing to recall, which FSRS treats as a success. https://forums.ankiweb.net/t/how-to-prevent-users-from-misusing-hard-ideas-are-welcome/49092

**So the app should** send FSRS only two ratings by default: Again for a failed or partial recall, Good for a pass. Offer Easy as an explicit learner action, never as a tutor decision. Do not use Hard for "partially right".

### 6.6 Separate populations need separate parameters

**[opinion, maintainer]** Anki FSRS FAQ, fetched: "it's usually better to have different presets" for dissimilar material.

**So the app should** keep three presets with their own parameters and review logs: tutor-graded prose, self-graded code, and anything mirrored from Anki (read-only). Self-graded reviews must never train the tutor-graded preset.

## 7. Metacognition and calibration

### 7.1 Judge after a delay, never straight after reading

**[meta]** Rhodes and Tauber (2011) and Thiede et al. (2003), carried from `2026-10-02-recall-structure.md`: delayed judgments of learning are far more accurate than immediate ones. Not re-fetched; nothing found this session disputes it.

**So the app should** ask for the coverage prediction only when the dump opens, and refuse to open a dump within 10 minutes of the excerpt pane last being visible for that scope.

### 7.2 Making a judgment does not itself teach prose

**[meta, abstract-level]** Double et al. (2018): making judgments of learning improved memory for related word pairs (g = 0.32) and word lists (g = 0.38), with no effect for unrelated pairs. A later study reported minimal influence on text passages (Ariel et al. 2021). Both seen only through search summaries of later papers that cite them, for example https://link.springer.com/article/10.3758/s13421-021-01258-y

**So the app should** treat the confidence rating as a measurement, not a learning activity. Keep it to one keystroke (1 to 4, or a 0-100 slider with 25-point stops) so it costs under two seconds.

### 7.3 Generation during retrieval improves self-assessment

**[single]** Endres et al. (2024), section 3.4: the retrieval-plus-generation group was the most accurate about its own knowledge.

**So the app should** compute calibration from answers that went through both steps of section 3.4, and show it weekly.

### 7.4 AI assistance inflates felt competence

**[single]** Wu, Belem, Fu, Steyvers and Smyth (2026), HCOMP 2026, arXiv 2608.23543, fetched: 124 participants on logic puzzles. Performance while AI help was available overestimated later unassisted performance for AI users and underestimated it for non-users. Time spent reasoning alone before asking predicted skill gain; the number of AI requests did not. https://www.alphaxiv.org/abs/2608.23543

**[review]** Walker and Vorvoreanu (2025), Microsoft, "Learning outcomes with GenAI in the classroom: a review of empirical evidence", fetched: recommends "supporting students' metacognitive calibration to reduce overestimation of their learning progress" and limiting copy-paste. https://www.microsoft.com/en-us/research/wp-content/uploads/2025/10/GenAILearningOutcomes_published_2025-12-16.pdf

**So the app should** record, per answer, whether any hint or lookup preceded it, and report retention separately for unaided and aided answers. Only unaided passes count toward "proven".

### 7.5 High-confidence errors are the best re-ask targets

**[replicated]** Hypercorrection, carried from `2026-09-28-reflection.md`. Not re-fetched.

**So the app should** re-ask a fail given with confidence of 75 or more later in the same session in a different form, and again the next day, and list such errors on the tracker.

## 8. Desirable difficulties and where they stop being desirable

**[review, abstract-level]** Chen et al. (2018), Frontiers in Psychology 9, 1483: testing and generation effects often fail with high element-interactivity material, when working memory is already loaded. A 2022 manuscript surfaced in the same search adds that conditions presupposing knowledge the learner lacks do not qualify as desirable difficulties; I did not read it. https://www.frontiersin.org/journals/psychology/articles/10.3389/fpsyg.2018.01483/full

**[meta]** Section 2.6 (weak testing effect in mathematics) and section 4.1 (blocking better for some materials) are the measured cases of this boundary.

**[single, from the learner's own logs]** `2026-09-27-a-learning-science.md` records a session that ended when a trace question presupposed an earlier chapter.

**So the app should** apply difficulty by state, not uniformly:

- A card never asked: plain cued recall, close to the learner's own wording.
- After the first pass: add step-2 elaboration.
- After passes on 2 distinct days: rotate to scenario, contrast and predict forms.
- Two fails in a row on one card: stop escalating. Show the excerpt pointer, mark the card for a prerequisite check, and offer to split it.

## 9. AI tutors

### 9.1 Unrestricted answer-giving harms unassisted performance

**[single, large field experiment]** Bastani et al. (2025), PNAS 122(26): about a thousand high-school mathematics students. The ChatGPT-style arm scored 17% lower than the no-AI control once access was removed; the safeguarded tutor largely removed the harm. Confirmed this session at abstract level; first cited in the prior research. https://www.pnas.org/doi/10.1073/pnas.2422633122

**[single]** Shen and Tamkin (2026), Anthropic, arXiv 2601.20245, research page fetched: 52 software engineers learning an unfamiliar async library. The AI-assisted group scored 50% on the follow-up quiz against 67% for hand-coding (Cohen's d = 0.74, p = 0.01), with no significant time saving. Debugging questions showed the largest gap. Among AI users, those who asked conceptual questions or requested explanations scored 65 to 86%; those who delegated or debugged through the AI scored 24 to 39%. The pattern analysis is correlational and the groups are tiny. https://www.anthropic.com/research/AI-assistance-coding-skills

**[single, abstract-level]** Lehmann, Cornelius and Sting (2025), arXiv 2409.09047: no average effect of LLM access; substituting use lowers understanding per topic, complementing use raises it; students prefer to substitute. https://arxiv.org/abs/2409.09047

**So the app should** give the tutor no route to produce an answer to an open question: the system prompt forbids it, and the app also rejects a tutor message for an open coding row if it contains a code fence longer than the strawman limit. Explanations of concepts already answered are allowed.

### 9.2 On-demand help is the specific problem; system-timed help is not

**[single]** Poulidis, Bastani and Bastani, "Self-regulated AI use hinders long-term learning", as described by the authors' institution, fetched: more than 200 chess-club students over three months. Students who could request help at will gained 30% against 64% for students whose help was timed by the system, and the gap persisted at follow-up. Skilled and motivated students over-requested too. Recommended fixes: rate limits, a delay before help, caps per session. I did not read the paper itself and could not confirm its review status. https://knowledge.wharton.upenn.edu/article/when-does-ai-assistance-undermine-learning/

**[single]** Wu et al. (2026), section 7.4: raising the cost of a request halved requests (3.33 versus 6.67), and solo reasoning time predicted gains.

**[single]** Singh, Brooks, Li, Kim and Wang (2026), arXiv 2604.19931, abstract fetched: 97 graduate students; drafting first and seeing AI help afterwards produced the best work, better than AI on demand; no significant difference in learning outcomes between conditions. https://arxiv.org/abs/2604.19931

**So the app should** build the limits into the interface:

- The hint control is disabled until the answer box holds a real attempt (at least 30 characters or 60 seconds with the question open).
- One hint level per failed submission, three levels at most, as in BookDojo's ladder.
- At most 3 hint requests per session by default, with the remaining count visible.
- No free-form chat with the tutor while a question is open. The prompt pane accepts commands (`/next`, `/drill`, `/hint`) and Confusions, which get pointers.

### 9.3 A well-designed tutor can beat a good class, and it did explain

**[single]** Kestin, Miller, Klales, Milbourne and Ponti (2025), Scientific Reports 15, fetched: crossover trial, 194 students; gains of 0.63 SD or more over in-class active learning, in a median of 49 minutes against 60. Design: pedagogy in the system prompt, problems walked one part at a time, and step-by-step solutions written by instructors and supplied to the model for accuracy. The authors leave "when should the tutor give answers" open. https://pmc.ncbi.nlm.nih.gov/articles/PMC12179260/

**So the app should** ground every grade in the excerpt text, sent with the question on every call, and require the tutor to quote the supporting lines. A grade with no quotable support is returned as "excerpt does not cover this", not as a judgment from model knowledge.

### 9.4 The grader is noisy in the middle of the scale

**[single, abstract-level]** Byun, Rajwal and Choi (2025), arXiv 2511.10819: GPT-4o grades correlated up to 0.98 with human graders on short-answer quizzes, but exact score agreement was 55%. Other preprints surfaced in the same search report agreement breaking down on mid-quality answers; I did not read them. https://arxiv.org/abs/2511.10819

**So the app should**:

- Reduce the scheduling decision to pass or fail (section 6.5); two categories are far more reliable than four.
- Have the tutor grade against a rubric of idea units fixed when the card is created, stored with the card, so the standard does not drift between reviews.
- Give the learner a one-key "contest" action that flips the grade, logs the override, and excludes that review from parameter optimisation.

## 10. Flashcard authoring

### 10.1 Making your own cards beats being handed them

**[single, six experiments, abstract-level]** Pan, Zung, Imundo, Zhang and Qiu (2023), Journal of Applied Research in Memory and Cognition 12(4), 574-588: user-generated flashcards beat premade ones by about d = 0.45 at a 48-hour test with time held constant; paraphrasing beat copying; the effect was absent in one of the six experiments. Earlier studies had found no benefit. Paywalled; seen through summaries. https://doi.org/10.1037/mac0000083

**So the app should** keep the learner as author of every Front. The tutor may draft a Back only from the excerpt and the learner's own correct answer, and the lint flags a Back that copies an excerpt sentence verbatim (more than 12 consecutive shared words).

### 10.2 Atomicity, cloze versus question-and-answer, code on cards

**[opinion]** The guidance in `2026-09-27-e-anki-cards.md` (Wozniak's minimum-information principle; Matuschak's focused, precise, consistent, tractable, effortful; Nielsen's "atomise after failure") is practitioner opinion. I searched for controlled comparisons of cloze against question-and-answer cards and of atomic against compound cards and found none. The prior file's own evidence labels were honest about this.

**[derived]** From section 2.2, a cloze deletion inside the source sentence leaves most of the cue in place, which is the high-support end of the scale. That argues for question-and-answer as the default on mechanism, not on a direct test.

**So the app should** ship these lint rules for the `## Front` / `## Back` format, each a warning the learner can dismiss, none a hard block except the first two:

- Exactly one `## Front` and one `## Back` per card, both non-empty. (error)
- Every code fence is closed and has a language tag. (error)
- Front contains one question; warn on more than one `?` or on "and" joining two questions.
- Front does not contain the Back's key term.
- Back is at most 40 words of prose; warn above that.
- Code blocks are at most 6 lines on a Front and 12 on a Back.
- Warn on enumerations of more than 3 items in a Back; suggest splitting.
- Warn when the Front is a bare term ("Mutex?") with no question.
- Warn on cloze-style blanks in a prose sentence copied from the excerpt.
- Warn when a card has no tag and no source row.

The preview must render exactly what AnkiConnect will receive (same Markdown-to-HTML path, same syntax-highlight CSS), side by side with the source, updating on each save.

### 10.3 Cards from failures

**[opinion]**, carried from the prior research: a failed or partial answer is the best card source; a confident error deserves a distinction card.

**So the app should** offer "make a card from this" on every failed review, pre-filling the Front box with the learner's own question text and leaving the Back empty for them to write first.

## 11. Programming skill

### 11.1 Worked examples for novel constructs, with self-explanation, then fading

**[meta / replicated]** Carried from `2026-10-03-skill-tracks.md` and `2026-09-27-a-learning-science.md` (expertise reversal, Kalyuga 2003; fading, Renkl and Atkinson; self-explanation g = 0.55, section 3.2). Not re-fetched beyond Bisra.

**So the app should** let a coding exercise link to a worked example in the book or docs by locator, never generate one, and require a typed one-line explanation per step before the exercise unlocks.

### 11.2 Parsons problems

**[review]** Ericson, Denny, Prather and colleagues (2022), "Parsons problems and beyond: systematic literature review and empirical study designs", ITiCSE working-group report, doi 10.1145/3571785.3574127. The report's abstract says it documents evidence of benefits and designs studies to fill gaps. The often-repeated claim that Parsons problems give equal learning in less time than writing code reached me only through secondary summaries. https://aaltodoc.aalto.fi/items/a77c8afa-0f57-4ef6-85d2-4f982776677c

**So the app should** not build a Parsons-problem mode in version 1. It needs tutor-written solution code, which conflicts with the no-solution rule, and the support is not strong enough to justify the exception.

### 11.3 Learning with AI help costs debugging skill most

**[single]** Shen and Tamkin (2026), section 9.1.

**So the app should** keep coding work in the learner's own editor pane with no tutor write access, and make "predict which tests pass, with confidence" a required field before a run is recorded.

### 11.4 Self-graded coding ("trust mode")

**[replicated]**, carried from the prior research: self-scoring is where overconfidence and premature dropping occur (Dunlosky and Rawson 2012; Kornell and Bjork 2008). Not re-fetched.

**So the app should** make the self-grade a checklist, not a single button:

- Started from a blank file: yes or no.
- Closed-book: yes or no.
- Predicted outcome matched: yes or no.
- Tests the learner wrote pass: count.
- Needed a lookup: yes or no.

A pass is recorded only when all conditions hold; otherwise the app records "solved with aid", which schedules the re-solve sooner and does not count toward "proven". Self-graded reviews use only Again and Good, live in their own preset (section 6.6), and appear in a separate tracker column labelled as self-reported.

### 11.5 Deliberate practice

I did not review the deliberate-practice literature this session and cite nothing for it. The spaced re-solve from a blank directory, already in BookDojo, is the practice form with support (sections 2.6 and 5.1).

## 12. Habits, streaks and daily tracking

### 12.1 Showing streaks raises effort, and modestly raises achievement

**[single, very large RCT, working paper]** Aulagnon, Cristia, Cueto and Malamud (2026), "Streaks to success? The effects of highlighting streaks on student effort and learning", Northwestern IPR working paper WP-26-05, fetched: 60,000 Peruvian students in grades 4 to 6 on a mathematics platform. Messages highlighting streaks, and personalised reminders, both increased use compared with generic reminders and control. Streaks worked on intensity; reminders on whether students showed up at all. Among 1,500 students tested at the end, the streak arm outscored control; differences from the other treatment arms were not significant. Marked as a draft by its authors. https://www.ipr.northwestern.edu/documents/working-papers/2026/wp-26-05.pdf

### 12.2 A visibly broken streak lowers engagement

**[single paper, seven studies, abstract-level]** Silverman and Barasch (2023), "On or off track: how (broken) streaks affect consumer decisions", Journal of Consumer Research 49(6), 1095-1117: intact streaks shown in a log raise later engagement relative to broken ones; the effect is stronger when the break is the person's own doing and weaker when the streak can be repaired. https://doi.org/10.1093/jcr/ucac029

### 12.3 Habits take months and vary enormously

**[meta, abstract-level]** Singh et al. (2024), Healthcare 12(23), 2488: reported median times to habit formation of 59 to 66 days, means of 106 to 154 days, individual range 4 to 335 days; consistent timing in the day helped. Health behaviours, not study. https://pubmed.ncbi.nlm.nih.gov/39685110/

**So the app should**, from 12.1 to 12.3:

- Show "days studied this week: 4 of 7" against a target the learner sets (default 5), and a 12-week grid of days. This keeps the visible-regularity benefit and has no single point of failure.
- Never show a "streak lost" message and never send a notification about a missed day.
- Count a day as studied only when at least one graded recall happened. Opening the app, reading, or ticking a box does not count.
- Offer one reminder, at a fixed time the learner chooses, phrased as the first concrete action ("3 reviews due, about 6 minutes").

BookDojo's rule was "no streak counters". The new evidence does not overturn it so much as refine it: regularity displays help, break displays hurt.

## 13. Where the evidence does not support what BookDojo does today

Each item names the current rule, the problem, and the change.

### 13.1 `/drill goals` mastery: "every card passed today and on 2+ different days"

- **"Passed today" for every card** forces a whole goal to be reviewed in one day whether or not the cards are due. Section 2.3: a same-day pass is not evidence of anything durable. It also means mastery can only be observed on a cramming day and silently lapses the next morning.
- **Two days** is below the three spaced relearning sessions the literature prescribes (section 5.1), and the rule sets no minimum gap, so Monday and Tuesday qualify.
- **Change.** A goal is mastered when every card under it is proven: unaided passes on at least 3 distinct days, spanning at least 7 days, no fail since the last pass. A goal is "current" while every card's predicted retrievability is at or above the desired retention. Show both: "mastered, current" or "mastered, 2 cards due". `/drill goals` then picks the cards blocking the nearest goal (fewest pass-days first) and reports "Goal 3: 5 of 7 cards proven; 2 need one more day".

### 13.2 Partial answers mapped to Hard

- CLAUDE.md rule 7 maps a partial answer to FSRS Hard. FSRS treats Hard as a successful recall and lengthens the interval (section 6.5).
- **Change.** Partial recall is Again for scheduling, with the 10-minute relearning step. Keep "partial" as a display label and for the elaboration field.

### 13.3 Desired retention 0.95

- Above the maintainers' default, at the expensive end of the curve, with the costliest review type (section 5.3). The prior research flagged this twice; it was left as the learner's call.
- **Change.** Default 0.90; 0.95 per tag by choice, with the simulated workload shown first.

### 13.4 One blended grade

- A four-level grade mixes "did you recall it" with "did you explain it well". Only the first is what FSRS models, and the grader is least reliable in the middle of a four-level scale (section 9.4).
- **Change.** Two fields, recall and elaboration (section 3.5).

### 13.5 "Never gives the answer", taken literally

- The evidence is against answers during the attempt (section 9.1) and against help on demand (section 9.2). It is not against corrective feedback after the attempt; typed-answer practice depends on it (section 2.5), and the best-performing tutor explained (section 9.3). The prior research made this point in September and it was only partly adopted.
- **Change.** Keep the rule for open questions and all code. After a graded prose answer, the app highlights the supporting excerpt lines itself. That is the learner's own source, shown by the app, so the tutor still writes no answer.

### 13.6 Interleaving "across chapters and tags" as a goal in itself

- For expository text the interleaving effect is not significant; the benefit is in confusable pairs (section 4.1).
- **Change.** Keep pooled drills for spacing. Add confusable links and contrast questions (section 4.2), and measure contrast questions, not the raw mix.

### 13.7 FSRS Easy awarded by the tutor

- The rulebook lets the tutor award Easy for "effortless" recall. The tutor cannot observe effort in typed text, and the maintainers suggest two buttons may be more accurate (section 6.5).
- **Change.** Easy is a learner action only.

### 13.8 Mastery in "two different forms, one in a later session"

- Same issue as 13.1 for tutor rows: two successes with one spaced is the minimum at which spacing helps at all. Proposal 8 in `2026-09-27-a-learning-science.md` asked for three.
- **Change.** Use the same "proven" definition everywhere, with the added requirement that at least two different question forms appear among the passes.

### 13.9 Things BookDojo does that the evidence supports as they are

Dump before cue; delayed dumps; pointer-only dump feedback; attempt before lookup; hint ladder capped at three; learner-authored topics and Fronts; learner vets every card; no multiple choice; reviews before new material; a tick never grades anything.

## 14. Tracker metrics worth showing

Each metric has a definition precise enough to implement. All are computed from the raw review log (section 6.2).

### Primary row (always visible)

- **True retention.** Passes divided by reviews, over first-of-day unaided reviews at an interval of one day or more, in the last 30 days. Shown next to the desired retention. Report it only once there are at least 30 such reviews; below that, show the count instead.
- **Recall events today.** Number of graded unaided recall attempts today, split as free-recall idea units recalled and cued questions answered.
- **Elaboration rate.** Of passed recalls in the last 7 days, the share whose elaboration field is not `none`, with the breakdown by form (why, example, contrast, predict).
- **Calibration gap.** Mean stated confidence minus actual pass rate, in percentage points, over the last 50 rated answers. Positive means overconfident. Beside it, the count of high-confidence errors (confidence 75 or more, graded fail) this week.

### Goal and schedule row

- **Proven cards per goal.** For each goal, cards meeting the "proven" definition over total cards, and the number currently below desired retention.
- **Spaced-success days.** For a card, the number of distinct calendar days with an unaided pass. The tracker shows the distribution (0, 1, 2, 3 or more).
- **Due load.** Cards due today, estimated minutes from the learner's own median answer time per mode, and cards overdue by more than 7 days.
- **Lapse rate and leeches.** Fails on cards that had a previous pass, as a share of reviews in the last 30 days; cards with 4 or more lapses listed by name for rewriting or splitting.

### Recall-structure row

- **Dump coverage and delta.** Idea units recalled over total for each dump; change against the previous dump of the same scope; predicted coverage minus actual.
- **Wrong units.** Count of commission errors in dumps this week; these are the confident-error supply for cards and contrast questions.

### Mix and independence row

- **Interleaving mix.** Share of consecutive question pairs in the last 7 days whose cards have different chapters; and, separately, the number of contrast questions answered between linked or sibling-tag cards. The second number is the one tied to evidence.
- **Unaided share.** Passes with no hint and no lookup over all passes in the last 30 days, and hints used per session against the cap.
- **Attempt-before-lookup rate.** Of answers with a recorded lookup, the share attested as looked up after answering.
- **Grade overrides.** Contested grades in the last 30 days as a share of reviews. A rising share means the rubric or the card is bad.

### Coding row (self-reported, labelled as such)

- **Blank-file re-solve rate.** Of re-solves due in the last 30 days, the share passing the full checklist in section 11.4.
- **Prediction accuracy.** Predicted passing tests against actual, and mean stated confidence against that accuracy.

### Regularity

- **Days studied this week** against the target, and the 12-week grid (section 12).

### Deliberately not shown

Total cards, total reviews, total minutes, points, levels, and longest streak. None predicts retention, and each rewards volume or card-making over recall. Minutes appear only as estimate versus actual for planning.

## 15. Design rules, in priority order

1. **Every study action is closed-book recall.** The excerpt pane is hidden while a question or dump is open. No re-read mode, no multiple choice. (2.1, 2.2)
2. **Dump first, cue second, per scope, after a delay of at least 10 minutes.** Re-dump at +1 and +7 days, then graduate the scope to cued questions. (section 1, 7.1)
3. **Two steps per question: recall, then self-generated elaboration.** Step 2 only after a pass; the tutor never supplies the example. (3.4)
4. **Two grades per answer.** Recall (pass or fail) drives FSRS. Elaboration (none, why, example, contrast, predict) drives the next form and the tracker. (3.5, 13.4)
5. **One success per card per day counts.** Same-day repeats are relearning, not evidence. (2.3)
6. **Proven means 3 unaided pass-days over at least 7 days with no fail since.** Goals are mastered when all their cards are proven, and "current" while retrievability holds. (5.1, 13.1)
7. **Attempt before help, and help is rationed.** Hint disabled until a real attempt; one level per failed submission; three levels; three requests per session. (9.2)
8. **The tutor writes no answer to an open question and no code.** Grades quote the excerpt; the app, not the tutor, highlights the source lines after grading. (9.1, 9.3, 13.5)
9. **Confidence before every grade, one keystroke.** High-confidence fails are re-asked the same session and the next day. (7.2, 7.5)
10. **FSRS gets Again or Good only; Easy is the learner's; never Hard for partial.** (6.5)
11. **Desired retention defaults to 0.90, per tag, with simulated workload shown before any change.** (5.3)
12. **Log raw reviews; keep the scheduler behind a trait; FSRS-6 defaults now, FSRS-7 when Anki adopts it; optimise only after about 400 day-plus reviews, monthly at most; separate presets for tutor-graded, self-graded and Anki.** (6.1 to 6.6)
13. **Interleave for contrast, not for its own sake.** Confusable links, sibling-tag pairs, one contrast question per pair; first exposure stays blocked; never inside a dump. (4.1 to 4.3)
14. **The learner writes every Front; cards pass lint and an exact-render preview before they can be sent.** (10.1, 10.2)
15. **Track retention, calibration, recall and elaboration counts and pass-days; show days per week, never a broken streak; self-graded coding is a checklist in its own column.** (11.4, 12, 14)

## 16. Not verified

Stated so that nothing above is mistaken for more than it is.

- **Classroom meta-analysis of retrieval, spacing and interleaving (Educational Psychology Review, 2025).** I saw only an author's announcement saying effects are smaller in classrooms and appear only when the underlying processes are actually elicited. I could not find the paper, its authors' full list or any effect size, so it is not cited as support.
- **The workload multiplier for 0.95 against 0.90.** The prior research says "roughly double", citing the FSRS wiki. The wiki page as fetched today contains no such figure. The direction is certain from the Anki manual; the size is not verified.
- **FSRS-7 internals.** Parameter count (34), two memory traces and continuous intervals come from a third-party port's documentation. The upstream release notes and README confirm FSRS-7 support and that the version is chosen by parameter count, but do not state the count. I could not expand the acronym in "Cost ADR".
- **Whether `rs-fsrs` (the scheduling-only crate) supports FSRS-6 or FSRS-7.** Its README does not say. The `fsrs` crate's README recommends a language-specific crate for scheduling only; check both before choosing.
- **py-fsrs's FSRS version.** Not stated on its repository page as fetched.
- **McDaniel (2023)** on elaboration before versus during retrieval: search summary only.
- **Double et al. (2018), Ariel et al. (2021)** on judgment-of-learning reactivity: search summaries only. I found no meta-analysis from 2023 onward.
- **Feedback timing.** No recent meta-analysis found. The individual studies surfaced disagree (one favouring immediate feedback, one finding no difference), and I read neither.
- **Successive relearning, 2024 to 2026.** No new studies found; the prescription rests on the 2011 to 2023 work cited in the prior research.
- **Silverman and Barasch (2023)** effect sizes: abstract-level only.
- **Poulidis, Bastani and Bastani:** read through the authors' institutional write-up, not the paper; review status unknown.
- **Lehmann et al., Byun et al., Pan et al., Singh et al. (habits), Chen et al. (2018):** abstract or summary level.
- **Parsons problems "equal learning in less time":** secondary summaries only.
- **Cloze versus question-and-answer, and atomic versus compound cards:** no controlled comparison found. The lint rules in 10.2 are opinion and inference.
- **Deliberate practice:** not reviewed.
- **Citations carried from the prior research files and not re-fetched:** Rawson and Dunlosky, Rhodes and Tauber, Thiede et al., Rohrer et al. (2020), Kalyuga, Renkl and Atkinson, Dunlosky and Rawson (2012), Kornell and Bjork (2008), hypercorrection, and the Wozniak, Matuschak and Nielsen card guidance. They were fetched when those files were written; I relied on that.
- **A second AI-tutor trial (LearnLM, 165 UK students, arXiv 2512.23633)** surfaced in search with a claim that human-supervised AI tutoring matched human tutoring. I did not read it and did not use it.

## Sources fetched or confirmed this session

Retrieval, elaboration, interleaving, spacing:

- Karpicke, J. D. (2025). Retrieval-based learning. Elsevier reference-work chapter 4.21. https://learninglab.psych.purdue.edu/downloads/2025/2025_Karpicke_Retrieval_Based_Learning_Review.pdf
- Murray, E., Horner, A. J., and Göbel, S. M. (2025). A meta-analytic review of the effectiveness of spacing and retrieval practice for mathematics learning. Educational Psychology Review 37, 75. https://eric.ed.gov/?id=EJ1478558
- St. Hilaire, K. J., Chan, J. C. K., and Ahn, D. (2024). Guessing as a learning intervention: a meta-analytic review of the prequestion effect. Psychonomic Bulletin and Review 31, 411-441. https://doi.org/10.3758/s13423-023-02353-8
- Mawson, R. D., and Kang, S. H. K. (2025). The distributed practice effect on classroom learning: a meta-analytic review of applied research. Behavioral Sciences 15(6), 771. https://doi.org/10.3390/bs15060771
- Donoghue, G. M., and Hattie, J. A. C. (2021). A meta-analysis of ten learning techniques. Frontiers in Education 6, 581216. https://doi.org/10.3389/feduc.2021.581216
- Bisra et al. (2018). Meta-analysis of self-explanation. Educational Psychology Review 30. https://doi.org/10.1007/s10648-018-9434-x
- Endres, T., Carpenter, S., and Renkl, A. (2024). Constructive retrieval: benefits for learning, motivation, and metacognitive monitoring. Learning and Instruction 94, 101974. https://doi.org/10.1016/j.learninstruc.2024.101974
- Brunmair and Richter (2019). Similarity matters: a meta-analysis of interleaved learning and its moderators. Authors' manuscript. https://www.psychologie.uni-wuerzburg.de/fileadmin/06020400/2019/Brunmair_Richter_in_press__2019_META-ANALYSIS_OF_INTERLEAVED_LEARNING.pdf

FSRS and Anki:

- fsrs crate 7.0.0 (2026-11-10). https://docs.rs/crate/fsrs/7.0.0
- fsrs-rs releases and README. https://github.com/open-spaced-repetition/fsrs-rs/releases
- srs-benchmark README. https://github.com/open-spaced-repetition/srs-benchmark
- haskell-fsrs package documentation (FSRS-7 model description). https://hackage-content.haskell.org/package/haskell-fsrs
- Anki releases. https://github.com/ankitects/anki/releases
- Anki manual, Deck Options. https://docs.ankiweb.net/deck-options.html
- Anki FAQ, Frequently asked questions about FSRS. https://docs.ankiweb.net/faqs/frequently-asked-questions-about-fsrs.md
- FSRS wiki, The optimal retention. https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-optimal-retention
- Anki forum, "When will Anki integrate FSRS-7?" (June 2026). https://forums.ankiweb.net/t/when-will-anki-integrate-fsrs-7/69997
- Anki forum, "How to prevent users from misusing Hard?". https://forums.ankiweb.net/t/how-to-prevent-users-from-misusing-hard-ideas-are-welcome/49092

AI tutors:

- Bastani et al. (2025). Generative AI without guardrails can harm learning. PNAS 122(26). https://www.pnas.org/doi/10.1073/pnas.2422633122
- Shen, J. H., and Tamkin, A. (2026). How AI assistance impacts the formation of coding skills. arXiv 2601.20245. https://www.anthropic.com/research/AI-assistance-coding-skills
- Poulidis, Bastani and Bastani. Self-regulated AI use hinders long-term learning (institutional summary, February 2026). https://knowledge.wharton.upenn.edu/article/when-does-ai-assistance-undermine-learning/
- Wu, S., Belem, C. G., Fu, S., Steyvers, M., and Smyth, P. (2026). How AI assistance affects human skill development: a study of learning with logic puzzles. HCOMP 2026, arXiv 2608.23543. https://www.alphaxiv.org/abs/2608.23543
- Singh, A., Brooks, C., Li, W., Kim, J., and Wang, X. (2026). Hint-writing with deferred AI assistance. arXiv 2604.19931. https://arxiv.org/abs/2604.19931
- Kestin, Miller, Klales, Milbourne and Ponti (2025). AI tutoring outperforms in-class active learning. Scientific Reports 15. https://pmc.ncbi.nlm.nih.gov/articles/PMC12179260/
- Lehmann, Cornelius and Sting (2025). AI meets the classroom: when do large language models harm learning? arXiv 2409.09047. https://arxiv.org/abs/2409.09047
- Walker, K., and Vorvoreanu, M. (2025). Learning outcomes with GenAI in the classroom: a review of empirical evidence. Microsoft. https://www.microsoft.com/en-us/research/wp-content/uploads/2025/10/GenAILearningOutcomes_published_2025-12-16.pdf
- Byun, G., Rajwal, S., and Choi, J. D. (2025). LLM-as-a-grader. arXiv 2511.10819. https://arxiv.org/abs/2511.10819

Cards, programming, habits:

- Pan, Zung, Imundo, Zhang and Qiu (2023). User-generated digital flashcards yield better learning than premade flashcards. Journal of Applied Research in Memory and Cognition 12(4), 574-588. https://doi.org/10.1037/mac0000083
- Ericson, Denny, Prather et al. (2022). Parsons problems and beyond: systematic literature review and empirical study designs. ITiCSE working-group reports. https://aaltodoc.aalto.fi/items/a77c8afa-0f57-4ef6-85d2-4f982776677c
- Aulagnon, R., Cristia, J., Cueto, S., and Malamud, O. (2026). Streaks to success? The effects of highlighting streaks on student effort and learning. Northwestern IPR WP-26-05. https://www.ipr.northwestern.edu/documents/working-papers/2026/wp-26-05.pdf
- Silverman and Barasch (2023). On or off track: how (broken) streaks affect consumer decisions. Journal of Consumer Research 49(6), 1095-1117. https://doi.org/10.1093/jcr/ucac029
- Singh et al. (2024). Time to form a habit: a systematic review and meta-analysis of health behaviour habit formation and its determinants. Healthcare 12(23), 2488. https://pubmed.ncbi.nlm.nih.gov/39685110/
- Chen et al. (2018). Review of desirable-difficulty failures with high element-interactivity material. Frontiers in Psychology 9, 1483. https://www.frontiersin.org/journals/psychology/articles/10.3389/fpsyg.2018.01483/full

Prior research in this repository that this document builds on: `Sample/BookDojo/research/2026-09-27-a-learning-science.md`, `2026-09-27-b-tutor-practice.md`, `2026-09-27-d-anki-integration.md`, `2026-09-27-e-anki-cards.md`, `2026-09-28-retrieval-practice.md`, `2026-09-28-reflection.md`, `2026-10-01-daily-todo.md`, `2026-10-02-recall-structure.md`, `2026-10-03-skill-tracks.md`, and the rulebook `Sample/BookDojo/CLAUDE.md` with `STUDY.md`.

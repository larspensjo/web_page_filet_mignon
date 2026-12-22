# Brief: does AI_portfolio see all important news?

**Status: Lars approved the audit on 2026-12-22 and it was run the same day.** The report names
holdings, so it is kept in a private folder outside both repositories. The figures in section 3 come
from reading existing files before the audit. They are not a measured miss rate.

**Goal.** AI_portfolio sees all important articles. Today nobody can say how close it is, because
the signal log only shows what arrived.

**Privacy.** This repository has a GitHub remote, so this brief names no holding, watchlist company
or position size. Named material stays in a private local folder outside both repositories.

## 1. What I recommend

1. Use the agreed definition of "important" (section 2).
2. Audit two past weeks, **30 November to 13 December 2026**, against a list of events built without
   looking at Harvester or AI_portfolio's log (section 4).
3. Follow each important event through six stages and record the first stage where it was lost, and
   whether it would have survived the later ones (section 5). Summarising is an extra stage beyond
   the five requested, because AI_portfolio normally receives AI summaries, not the article text.
4. Decide on fixes only after that.

**Time limit:** Harvester keeps only its latest 5,000 search results. By my estimate, those from 30
November start to disappear after about five more daily runs. The stored results carry no search
date, so this is worked out from the articles saved around them. A private copy is needed before
then (decision 1), or the audit period has to move later.

**What the result will mean:** coverage of the important events that the independent sources found.
No audit of this kind can prove that every important article arrived.

## 2. Definition of "important"

Lars chose the two levels on 2026-12-22 and added two purposes. News must show whether **the thesis is
getting stronger or weaker**, and help find **assets that are mispriced if the thesis holds**.

**The test: would AI_portfolio have had to change or re-check something it relies on, had it known
this on the day?** That includes the thesis and the view of what an asset is worth. The thing judged
is an *event*, not an article. Ten articles about one event count once.

### Must see

Any one of these is enough:

1. **It touches a written decision condition.** The event meets, or clearly moves towards or away
   from, a holding's or watchlist company's listed condition ("hinge"), an open decision, or a
   registered test that would prove an investment assumption wrong.
2. **A holding reports something material.** Results or guidance; a large contract won, lost or
   changed; financing; a merger or sale; a change of top leadership; a major delay, outage or
   product failure; a legal or regulatory action.
3. **A rule changes what tracked companies may do.** An adopted or blocked law, export rule, court
   ruling or permit that affects what they can build, sell, power or launch.
4. **It strengthens or weakens the thesis.** A new, dated fact or figure that bears on one of the
   assumptions in `Foundations.md`, whichever company it comes from and even if no registered test is
   met.
5. **It suggests a holding or watchlist company is mispriced, given the thesis.** Either a new fact
   changes what the asset should be worth under the thesis and the market has not followed, or the
   price or market expectations move clearly while the thesis facts have not.

### Should see

6. **A watchlist company's investment case changes** in a way items 1-5 do not cover. For example a
   listing, funding round, takeover, failure or major product launch.
7. **A theme gets new evidence** that does not bear on an assumption of the thesis.
8. **A possible new candidate.** A listed company AI_portfolio does not track fits item 5. This is
   reported as its own group, because Harvester mostly searches for names already tracked and may
   rarely find these.

### Not important

Ordinary price moves, single analyst targets, opinion, forecasts from market-report sellers, roundups
with nothing new, and retellings of something AI_portfolio already knew.

### Rules that keep the judgement fair

- **Judge with that day's knowledge.** Use AI_portfolio's files as they stood in git the day before
  the event, so hindsight and later edits do not count.
- **Bad news counts the same.** Evidence against a holding or an assumption is as important as
  evidence for it.
- **Thesis evidence has a bar**, or almost all AI news would count. It must be strong enough to be a
  candidate for the "best datum" that AI_portfolio's thesis check names for that assumption. The
  raters note which assumption it bears on, and whether it strengthens or weakens it.
- **Mispricing has a bar.** The raters name the thesis fact, what the market appears to believe, and
  the source for each. For a price move alone, the floor is 15% within a week relative to the
  company's sector. The audit checks whether such news arrived, not whether the asset really is
  mispriced.
- **Position size sets the bar for item 2 only.** Large and medium holdings: every item listed.
  Small holdings: only what could change the reason for owning them.
- **Rumours count only from an established outlet citing its own sources**, and only if they would
  matter when true. They are marked unconfirmed, as AI_portfolio does.
- **"Large" and "major" have a floor.** Worth at least 5% of the company's yearly revenue or,
  without a figure, bearing on a condition or risk named in the company's file.
- **"Clear shift" in expectations** means the published average estimate moved by at least 10%.
- **"Moves towards or away from" a condition** means a new figure or decision about the very thing
  the condition measures.
- **Must-see wins.** A watchlist event that touches a written condition is must-see, not should-see.
- **A follow-up is a separate event** only if its new fact would pass the test on its own.
- **The deciding fact is written down when the list is made**, before anyone looks at coverage.
- **Fallback.** Only 20 of the 101 company files list conditions in the current form (134 in total).
  For the others, use the file's stated risks and reasons for tracking.

### What "saw" means

Harvester **delivered** an event when the **deciding fact** was in the summary text it sent, even
inside a digest, no later than the first archive ending at least 24 hours after the event became
public. The saved article does not count unless the archive carried its full text. The number of
days from event to delivery is reported for every event: searches run almost daily, but archives in
this period were two to five days apart.

AI_portfolio can also learn of an event by its own web checks or from a document Lars supplies. That
is reported as a second figure, **known by any route**, and never hides a Harvester miss.

Three weaker outcomes are reported separately:

- **late:** it arrived in a later archive, up to the one of 20 December;
- **thin:** the event arrived, but the deciding fact did not;
- **second-hand only:** no original source or established outlet arrived.

## 3. Where news can be lost today

| Stage | What can go wrong | What the files show |
|---|---|---|
| Discovery | Not searched for, not returned, or cut by a per-search limit | Every tracked company still being followed has a search term. The 23 themes do not: only two searches are purely thematic and one is partly so, plus one general alerts feed. In the last three runs the limits held back 63, 46 and 207 new results. |
| Download | Site refuses, or is on the temporary block list | 1,812 of the latest 5,000 search results (36%) have no saved article. Much is low-value stock commentary, but major wire services, newspapers and press-release sites are blocked too. |
| Triage | No usable text, or the lowest priority | In the last archive window about 25 of 365 articles had no priority. Many had been saved with empty text. |
| Summary | The deciding fact is left out or cut off | All 133 documents in the last archive are summaries. Harvester cuts each key point at 256 characters, and 30 of the 133 contain a point that appears to be cut off there. Long articles are also shortened before the AI reads them. The archive score is based on the summary too. |
| Archive selection | Score below 60, or merged into another article on the same event | From 27 November to 20 December, 1,041 of 2,962 articles were passed on (35%). Of those held back, 111 had top priority. In the last window, 9 of 15 such articles had been merged into one that was passed on; the other 6 had not. |
| AI_portfolio intake | Not read, wrongly dropped, or not recorded | One batch lists 13 articles screened by title only. Other batches do not list any. |

Four findings matter most for the audit:

- **Harvester already has its own definition of "important".** The AI that rates articles follows
  general instructions. The archive-scoring part describes the main investment themes, but neither
  part contains decision conditions, registered tests or a list of tracked companies, so must-see
  rule 1 is invisible to it. The audit compares those instructions with section 2.
- **A refused article is not tried again.** Harvester marks a link as seen before the download. If
  the site is blocked or refuses, that link does not come back within the audit period. In the last
  three runs, 129 of 478 links were skipped because of the block list and 41 failed. The event
  survives only if another outlet has it.
- **Links over the limit may expire.** They stay eligible, but half of the 20 searches look back
  only one day, so many will be gone by the next run. Runs were almost daily in this period; 13
  December had none.
- **Most evidence is short-lived.** Each new archive replaces the last, the run log starts at 20
  December, and links cut by the limits are counted but not listed.

**Five events traced as a trial of the method.** They were picked by hand, so they say nothing about
rates.

| Event | Outcome |
|---|---|
| Large holding's quarterly results | Saved articles were digests and commentary. The archive had the main points but not the revenue figure. AI_portfolio got the filing from a document supplied separately. **Thin.** |
| Reported chip project between two holdings | Original report not saved. Reached AI_portfolio inside one digest. No entry in the log or company files, and no reason given. **Possible intake loss.** |
| Watchlist company's reported merger talks | Saved and given top priority, then held back. Not in the archive. **Lost at selection.** |
| Customers seeking to renegotiate contracts with two holdings | Original report not saved. Reached the archive in a digest, but not the log. **Possible intake loss.** |
| Holding's large factory expansion | Reached the archive and was recorded. **Seen.** |

## 4. Independent list of events

**Rule: fetch by date, never by name.** Whole days are downloaded and matched to companies and
themes on this machine. No company, theme or position appears in a request, and no web search is
used.

**Rule: Claude sessions only.** AI_portfolio's contents are read only by Claude, which already
processes AI_portfolio every morning. No other AI service sees them, Codex included.

| Source | Covers | Checked today |
|---|---|---|
| Techmeme daily page | Technology, chips, AI labs, financing | Works for a past date |
| Federal Register, by date | US rules, export controls | Works |
| Wikipedia current events, by date | World events, conflict, major law | Works |
| US securities regulator's daily files | Company filings, including many foreign companies | Works for a past date with a contact address (decision 3) |
| Whole-market price lists, by date | Price moves for the mispricing items | Not checked; none chosen yet |
| Date pages of an energy, a space and an Asian business outlet | Weak spots of the other sources | Not checked |

**Filings need whole-day packages.** The daily list gives only the company and the type of filing.
Opening one filing would reveal the company, so the audit uses the regulator's package of all
filings for a day. These exist for all ten working days of the period, about 12 GB in total. They
are downloaded one at a time and searched on this machine; only the filings needed are kept. For the same reason, links are never followed for selected events only.

**Steps**

1. Two agents screen the same downloaded days separately, so neither depends on what the other threw
   away. Each gets the definition, the company names and AI_portfolio's conditions, risks and tests
   as of the day before each event.
2. They do not get Harvester's output, the signal log, news history from the company files, later
   versions, or the five trial events above.
3. Each records publication time with time zone, the deciding fact, source link, the rule from
   section 2, and must or should. If the time is unknown and decides on-time or late, the timing is
   marked uncertain.
4. Lars settles disagreements, at most 20. If there are more, the definition is too vague: it is
   fixed and the rating is redone before going on.
5. The list is then frozen, before anyone looks at what Harvester found.
6. AI_portfolio's log is compared last. Important events found only there show how incomplete the
   independent list is. They are reported separately and never added to the main figures.

**Expected size:** 60–80 events. If 54 of 60 were seen, chance alone would give a range of about 80%
to 95%. The list is not a random sample of all news, so the real uncertainty is larger. If fewer
than 30 are must-see, extend the period as far as the evidence allows.

**Known bias:** these sources lean towards the US and large companies. They also overlap with
popular headlines that Harvester's searches are likely to return, so the result may look better than
it is. Results are therefore split by holdings, watchlist and themes, and by region.

**Slow-moving evidence is checked separately.** Many registered tests rely on series such as prices,
margins or utilisation. A newly published figure counts as an event, but a slow trend does not. For each such test, the audit notes only whether
any usable figure arrived in the period.

## 5. Measuring misses at each stage

For each event, find every article that carries it, then follow **each article and the deciding fact
together**. The event survives a stage only if at least one article gets through with the fact
intact. Two articles cannot be combined: one that has the fact but is held back does not help
another that reaches the archive without it. One blocked article is not a miss if another gets
through.

Each event gets one of three results per stage: **confirmed passed**, **confirmed lost**, or
**unknown**. Stages after a loss are marked "not reached".

| Stage | Passed when | Evidence for a past period | Weak point |
|---|---|---|---|
| 1. Discovery | At least one article was found | Stored search results, saved articles | Cannot separate "not returned" from "cut by the limit", so these are one group. Links from the news feeds are recorded only if saved, so a feed article that failed is unknown |
| 2. Download | At least one was saved with usable text | Saved articles, run log from 20 December | For older failures the reason is unknown. Today's block list does not show what was blocked then |
| 3. Triage | At least one got priority 2 or higher | Stored AI ratings | Articles with very little text are dropped before rating, and count as a separate cause |
| 4. Summary | At least one stored summary contains the deciding fact | Stored summaries compared with saved articles and, where kept, the text the AI was given | "Deciding fact" is a judgement, so a second reader checks it |
| 5. Archive selection | At least one was in the archive, or was merged into one that carries the same fact | Rebuilt from stored scores | Old archives are gone. Matching totals is not enough. Each result needs evidence for that article, such as AI_portfolio's log naming it; otherwise it is unknown |
| 6. Intake | The log or a company or theme file records it, with its route. A stated, sound reason for dropping it is counted separately | AI_portfolio's git history and batch notes | A silent drop cannot be told from an unread article, except for the latest archive, where a reading record still exists |

**Reported results**

- **Main figure:** must-see events that Harvester delivered, out of the whole frozen list, as a
  lowest and highest value: all unknowns counted as lost, then all counted as delivered.
- **Second figure:** share known to AI_portfolio by any route.
- **Days** from event to delivery.
- **By purpose:** decision conditions, company news, rules, thesis, mispricing and new candidates.
- **Strengthening against weakening** thesis news. If weakening news is lost more often, AI_portfolio
  gets a picture that is too favourable.
- **Per stage:** the number of events lost, and that number divided by events that reached the
  stage. A separate estimate, never mixed with the measured results, says whether each lost event
  would probably have passed the later stages. This avoids fixes that only move the loss. Batch size
  is noted, since larger archives may leave more unread.
- **Late, thin and second-hand** counts.
- **Every missed must-see event by name**, with stage and cause, in the private report.
- **Wrong merges:** articles merged as "same event" that were not.

**A check in the other direction.** Also read 70 held-back articles chosen at random: 30 with
priority 4–5, 20 with priority 2–3, 10 with priority 1 and 10 without a priority. This finds
important events the independent list missed. It gives examples, not an overall miss rate.

**Unknown is an allowed answer.** Missing evidence is never reported as a confirmed pass or miss.

**Done when** the event list is frozen, every event has one result per stage, a second reader has
checked 20 traces, and the report either names the stage that loses most must-see events or says
that the evidence cannot settle it.

## 6. Limits of this work

- No code, settings, search or prompt changes; no live Harvester runs; no paid API calls.
- AI_portfolio and Harvester's `output/` are read only.
- Lasting measurement would need Harvester to keep each archive and to list links cut by limits or
  blocks. That is a later proposal, not part of this audit.
- Telling the rating AI about holdings or decision conditions would send portfolio contents to
  OpenAI. The audit will not assume that fix is allowed.
- Separate from this audit: Harvester's normal searches already send company names to Brave, and
  article text goes to OpenAI. The audit adds nothing to that.

## 7. Decisions for Lars

1. **May the short-lived evidence be copied now to a private folder on this machine?** Decided
   2026-12-22: yes (Lars left the choice to Claude). The copy is outside both repositories. It does
   not approve the audit, and the raters do not see it until their list is frozen.
2. **What counts as important?** Decided 2026-12-22 by Lars: two levels, plus news that strengthens or
   weakens the thesis, plus signs of mispricing given the thesis. The wording and the numerical floors
   in section 2 are Claude's and can be changed until the event list is made.
3. **May the US filings be fetched with a contact address?** Decided 2026-12-22 by Lars: yes, with a
   tagged address used only for this site. It is not written here, because this repository is on
   GitHub. Requests show the address and a date, but no company.

**Settled unless Lars objects:** the period is 30 November to 13 December, if the copied evidence
turns out to cover it. Searches ran every day but the last, and later archives show late arrivals.

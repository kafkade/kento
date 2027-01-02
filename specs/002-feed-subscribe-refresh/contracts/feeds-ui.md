# Contract: feeds in the app (iPhone and Mac)

Part of [plan.md](plan.md). This fixes what each screen must do and say, not how it looks.
Placement was decided from mockups
([PD-1](plan.md#pd-1-where-the-feed-list-lives)):
[placement](../mockups/pd1-placement.png) and [feed screens](../mockups/feed-screens.png).
The mockups are placement and flow references; the visual design comes with #254. Views
that suit both platforms go in `Kento/Shared`; each platform's layout goes in `Kento/iOS` or
`Kento/macOS` (R-13).

## Placement (PD-1)

- **iPhone:** an icon-only **Feeds** button (feed symbol) beside Filter in the Inbox navigation
  bar pushes the feed list, with "‹ Inbox" to go back. Its VoiceOver label is "Feeds". The
  four tabs are unchanged.
- **iPhone Inbox:** when any feed is failing, a line under the Inbox title says
  "1 feed couldn't update" (or "{n} feeds couldn't update"). It opens the feed list filtered to the failing feeds, and it
  isn't shown when no feed is failing. An offline run changes no feed's health, so it changes
  neither the line nor the count.
- **Mac:** a **Feeds** section in the sidebar, after the Library places:
  - **All Feeds** opens the feed list;
  - feeds without a folder come next, then the folders, whose feeds appear under them when
    expanded;
  - a failing feed shows a warning symbol, with the VoiceOver label "{title}, failing".
  - Choosing a feed lists its items in the middle column, with the reader on the right.
- **Tapping a feed** (iPhone) or choosing it (Mac) shows that feed's items, newest first
  (`items_in_feed`), with the same rows and triage actions as the inbox.

## Refresh triggers (FR-008, FR-014, D3, D4)

| Trigger | iPhone | Mac | Calls |
| --- | --- | --- | --- |
| Launch | after the library opens | same | `refresh_feeds(Automatic)`, only when the network path is satisfied |
| Return to foreground | `scenePhase` → `.active` | app becomes active | same |
| Pull to refresh | on the inbox list and the feed list | — | `refresh_feeds(AllFeeds)` |
| Refresh command | — | menu item **Refresh Feeds** (⌘R) and a toolbar button | `refresh_feeds(AllFeeds)` |
| One feed | in the feed list: swipe or context menu **Refresh** | context menu **Refresh** | `refresh_feeds(OneFeed)` |
| Background | `BGAppRefreshTask`, best effort | — | `refresh_feeds(Automatic)` |
| Leave foreground, restore starts, background time runs out | | | `cancel_feed_refresh()` |

`AppEnvironment` owns the one refresh in flight. It starts refreshes in a detached task, as
`finalizePendingCaptures` does. It never starts one while `isRestoring` is true, and when a
refresh adds items it posts `.kentoLibraryDidChange`.

## Feedback: no dialogs (FR-014, SC-005)

- No alert, sheet, or banner for any automatic or all-feeds refresh outcome.
- While a refresh the reader started is running, the pull-to-refresh spinner or an inline
  progress indicator shows it. Automatic refreshes show nothing while they run.
- The feed list shows a one-line status:
  - "Updated just now" or "Updated 12 minutes ago";
  - "Offline: showing what's already here" after an offline run;
  - "1 feed couldn't update" (or "{n} feeds couldn't update") after a run with failures, which
    opens a filter of the failing feeds.
- VoiceOver announces the status when a refresh the reader started finishes.

## Feed list (FR-007, FR-015, story 4)

- Feeds are grouped under their folders (nested), and feeds without a folder are at the top
  level. Each group is sorted by title.
- Each row shows the feed's title and its health:
  - **Ok**: "Updated {relative time}".
  - **Never updated**: "Not updated yet".
  - **Failing**: a warning symbol *and* the word "Failing", then the last error in plain words
    and "Last updated {relative time}" (or "Never updated"). It doesn't rely on colour alone
    (N-07).
- Row actions:
  - **Refresh**;
  - **Copy Address**;
  - **Unsubscribe**, a destructive action with a confirmation: "Unsubscribe from {title}?
    Items you've read, saved, highlighted, tagged, or filed stay in your library; unread
    items in the inbox from this feed are removed."
- When the list is empty: "No feeds yet", with a **Subscribe** action.
- Every control has a VoiceOver label, and the rows support Dynamic Type.

## Subscribe flow (FR-001 to FR-005, stories 1 and 3)

1. **Subscribe** opens a form: a single address field (URL keyboard, no autocorrect or
   autocapitalisation), prefilled from the clipboard only when the reader taps **Paste**.
   Then **Subscribe** and **Cancel**.
2. While it works: the field is disabled, with a progress indicator and "Looking for the
   feed…". **Cancel** closes the form. A subscribe already under way may still finish; the
   feed then appears in the list as usual.
3. The outcome:

   | Outcome | What the reader sees |
   | --- | --- |
   | `Subscribed` | The form closes. The feed appears in the list, and its items appear in the inbox. The status reads "Subscribed to {title}: {n} new items". |
   | `ChooseFeed` | A list of candidates, each showing its title (or address) and its address. One the reader already follows is marked "Subscribed" and can't be chosen. Choosing one subscribes to it. |
   | `AlreadySubscribed` | "You already follow {title}." with **Show Feed**. |
   | `Offline` | "kento needs a connection to subscribe." |
   | `NoFeedFound` | "kento didn't find a feed at this address." |
   | `NotAFeed`, `HttpStatus`, `Unreachable`, `TooLarge`, `InvalidAddress` | The error's message, inline under the field. |

   Errors appear inline in the form, not as alerts, and the address stays editable.

## Inbox

- Feed items already show their source through `source_name`, and the iPhone inbox's filter
  picker lists feed titles (`InboxView.swift:145`). Titles of unsubscribed feeds stay in the
  picker while kept items still carry them.
- Pull to refresh on the iPhone inbox runs `AllFeeds`.

## UI checks (local only; `./scripts/ui-checks.sh`, not in CI)

`KentoUITests` cases serve their feeds from a fixture server that the UI test starts in its
own process on localhost (a Network framework listener), and type its `http://localhost:<port>/…`
addresses into the subscribe form. No new launch argument is needed. The cases:

- iPhone: subscribe → items in the inbox; a page with several feeds → choose one; offline
  subscribe message; a failing feed shows "Failing" with its reason; unsubscribe keeps a
  tagged item and removes an untouched one.
- Mac: subscribe from the feed list; ⌘R refreshes; unsubscribe.

Real-device runs are deferred until the Apple Developer enrollment (#263).

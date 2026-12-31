# Your inbox

Roughly This leaves work here for a coding agent. Each piece of work is one folder, and where that folder is says how far it has got:

- `.roughlythis/inbox/` is waiting for someone to take it
- `.roughlythis/active/` is being worked on
- `.roughlythis/done/` is finished

Every path here starts at the main checkout. Run the commands from there as they are written, without a `cd`. From a worktree, put the main checkout's path in front of each `.roughlythis`.

Several sessions may share this inbox, so the moves matter. Do not copy a folder, rename it or keep a list of them.

## Take one

1. Look in `.roughlythis/inbox/`. Take the one the user named. If they named none, take the one whose `brief.md` has the earliest `sent`.
2. Before you read further, claim it and move it in one command: `mkdir .roughlythis/inbox/<name>/claim && mv .roughlythis/inbox/<name> .roughlythis/active/`. Only one session can make `claim`, so do not use `mkdir -p`, which hides that someone else already did. Leave `claim` where it is.
3. If `mkdir` fails, another session has it: take the next one. If `mkdir` worked and the move did not, it is yours: try the move again.
4. If a folder stays in `.roughlythis/inbox/` with a `claim` in it, a session stopped while taking it. Do not take it. Tell the user, and remove `claim` if they say nobody has it.
5. Leave what is already in `.roughlythis/active/` alone unless the user says it is yours. Another session may be working on it.
6. Tell the user in one line what you picked up.

## Build it

Read `brief.md`, then `background.md`, and look at every picture in `wireframes/`. If there is already a `result.md`, an earlier session started this: read it too. The brief says what is wanted and how to check it. How to build it is up to you, within this project's own rules. If the brief is wrong about the code, trust the code and say so.

Do not edit the files you were given.

## Finish

Write `result.md` in the work's folder: what you changed, with paths, how you checked it and what came of that, and anything you left out or did differently. Keep it short. The founder reads it in Roughly This. Then move the folder: `mv .roughlythis/active/<name> .roughlythis/done/`.

If you have to stop before it is finished, write in `result.md` how far you got and what is in the way. Then give up your claim and move the folder back: `rmdir .roughlythis/active/<name>/claim && mv .roughlythis/active/<name> .roughlythis/inbox/`.

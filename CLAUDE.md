# Roughly This

- Roughly This is always its own example: in prompts, tests, docs, mocks, screenshots and trial runs. Do not invent another product.
- Try every build with `npm run try`. It opens the working tree on a throwaway copy of the real Roughly This product, with a clone for its folder. `npm run try -- --fresh` opens it empty, as on a first run. Never set up trial data by hand.
- The last step of every job, every time: close the founder's own app, open it again by hand and bring it to the front, then check it is on the newest `main`. Do this right before you say the work is done, even if you already reopened it along the way. Run it with `npm run tauri dev -- --no-watch`, so it never restarts by itself. First close any trial window, and make sure the PM is not working and nothing is half-typed.

<!-- roughly-this:start -->
## Roughly This inbox

Roughly This is the app that plans this product. It leaves work for you in `.roughlythis/inbox/`. When the user says there is something in your inbox, read `.roughlythis/README.md` and follow it.

`.roughlythis/` is beside this file and Git ignores it. If you are in a worktree it is not there: use the one in the main checkout, which is the first path that `git worktree list` prints. Build in your own checkout, not in that one.
<!-- roughly-this:end -->

# Roughly This

- Roughly This is always its own example: in prompts, tests, docs, mocks, screenshots and trial runs. Do not invent another product.
- Try every build with `npm run try`. It opens the working tree on a throwaway copy of the real Roughly This product, with a clone for its folder. `npm run try -- --fresh` opens it empty, as on a first run. Never set up trial data by hand.

<!-- roughly-this:start -->
## Roughly This inbox

Roughly This is the app that plans this product. It leaves work for you in `.roughlythis/inbox/`. When the user says there is something in your inbox, read `.roughlythis/README.md` and follow it.

`.roughlythis/` is beside this file and Git ignores it. If you are in a worktree it is not there: use the one in the main checkout, which is the first path that `git worktree list` prints. Build in your own checkout, not in that one.
<!-- roughly-this:end -->

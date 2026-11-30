# 派包固定规矩

每个代码包的简报末尾附上这一页（协调者 2026-11-25 用过的版本）。

# Fixed rules for every package (read carefully)

Environment (Git Bash):
  export PATH="/c/rust/cargo/bin:$PATH" RUSTUP_HOME='C:\rust\rustup' CARGO_HOME='C:\rust\cargo'
  export CARGO_TARGET_DIR='Z:\rust\target\<package>'   # your own target dir, never main's
Work ONLY in your worktree C:\rust\wt\<package> (branch <package>, based on current main). Never touch the main checkout at C:\Users\彭诗迪\Desktop\Personal Brain\knowledge-engine.

Rules:
- Read knowledge-engine/CLAUDE.md first, then the design doc section named in your brief. Load the lean-change skill.
- Check current state first: if file:line, function names or behaviour in the brief / design don't match the code, stop and hand back instead of forcing an old plan.
- Fix root causes, no patches, no defensive code. One job per file; rules apart from drawing; numbers in the theme / settings as data, not in code.
- One entry point per thing. Don't duplicate an existing helper; search first.
- Changes outside the brief: list each one in the hand-back, even one line.
- If you change a mechanism that docs/ownership.md or a file's own doc comment describes, update that in the same commit.
- Don't edit shared docs (roadmap.md, architecture.md, data.md, design docs not listed in your brief); write the doc sentences in your hand-back.
- git: only `git add` your own files, never `commit -a`, never push, no reset --hard. Commit locally on your branch.
- Never touch crates/kb-render/src/readback.rs.
- Don't open windows. Screenshots only via offline `kb-app <vault> --shots <group> <dir>` or the bench; use the demo / a temp vault, never the user's real vault.
- Dependencies only from crates.io official source; pin exact versions (`=x.y.z`), write them into docs/architecture.md selection table wording in your hand-back.
- Screenshots stay local: `shots/` and `lab/out/` are git-ignored; never commit PNGs, just give the folder path in the hand-back.
- Tests: compile (`cargo build --workspace`, no warnings) and run only the tests of crates you touched. Run `powershell -File scripts/gen-code-map.ps1`, `scripts/gen-system-map.ps1`, then `scripts/check.ps1` (must have no red) before committing.
- If you used >150 tool calls or are stuck 3 rounds on one problem, hand back what you have.
- Don't wait on long background jobs and then stop: run builds in the foreground (timeout up to 600000 ms).

Hand-back (send as your final report): commit hash; check.ps1 result line; tests run; changes outside brief (or "none"); assumptions not verified; interface wording (new public fns / theme keys / commands); doc sentences for shared docs; screenshots dir if any.

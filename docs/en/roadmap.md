# Roadmap

> Source: the "总体路线" discussion draft of 2026-10-28. This page turns it into the executable version that lives in the repository.
> Positioning and boundary are in [product.md](product.md), which also records where the roadmap and Cinder's current state disagree.

## The shape

```
Cinder MCP memory layer     ↑ copilot (Agent, Tauri)             ↑ local models (Ollama / llama.cpp / MLX)
                             ↑ tool layer (Git / Shell / file index / database CLI)
                             ↑ mainstream clients (Claude Code / Cursor / VS Code / JetBrains)
```

The memory layer is open over MCP; the copilot itself only does "local model entry + command execution + memory panels".
Here **"copilot" means this product** (Warden) — **not** GitHub Copilot.

**It and the Cinder Desktop app are two products**: the desktop app is the **workbench** (browse,
edit, approve, govern), the copilot is the **assistant** (read, chat, execute). They share the memory
layer and the protocol — not the interface, and not the lifecycle.

## Phase 0: repository and positioning (1 week) — done

Split the copilot out of Cinder explicitly, making it **its own product**, while keeping it tightly
bound.

- Create the `warden` repository (formerly `repotory-agent-shell` → `repotory-agent`, renamed on 2026-11-04; renamed again to `sky-jiangcheng/warden` on 2026-11-05);
- Position it: an **independent copilot** that talks to Cinder MCP by default;
- Lock the stack: Tauri v2 + Rust backend + TS frontend;
- Ollama first as the model entry, llama.cpp / MLX later;
- Default model Qwen3 8B Q4, proven on an M4 Pro first;
- Define the first-version boundary: chat, read project, run commands, memory panels, human confirmation.

**Progress so far**: done. The repository and skeleton are in place, the positioning/boundary/decisions live in [product.md](product.md), and the first screen shows the detected memory layer, model runtimes, and the **wake-up entry (the tray)**.
The CI gates (docs mirror, frontend build, `cargo fmt` / `clippy` / `test`), the brand icon, and the tray (ADR-0047 decision 5) are all in place.

## Phase 1: wire up the MCP memory layer (1–2 weeks) — the data path is done

Make the copilot consume Cinder's memory reliably.

- Confirm these MCP tools are stable: `repotory_context`, `repotory_handoff`, `repotory_notes_search`, `repotory_projects_list`, `repotory_scan` (the original roadmap's `repotory_pending` and `repotory_snapshot` do not exist in Cinder — see [product.md, open question 1](product.md#1-repotory_pending-and-repotory_snapshot-do-not-exist-in-cinder));
- **Fetch the tool list dynamically**: use MCP's `tools/list` in place of the hardcoded copy (it has
  already drifted — see [product.md, the memory-layer contract](product.md#the-memory-layer-contract));
- Implement the MCP client on the Agent side (**copy the path the two IDE plugins already walk**:
  spawn the `repotory-mcp` child process over stdio):
  - auto-discover the local Cinder MCP;
  - check the connection at startup;
  - degrade to plain chat when it fails (**the first screen has to say "no `repotory-mcp`, no memory" — no pretending**);
- Minimal proof:
  - open a repository;
  - the Agent calls `repotory_context`;
  - the context goes into the model request;
  - the answer is written back with `repotory_handoff`.

No UI polish in this phase — the data path comes first.

**Progress so far**: **the data path is done**.

- **A Rust MCP stdio client** (`src-tauri/src/mcp_client.rs`): `initialize` → `notifications/initialized` → `tools/list` / `tools/call`,
  one handshake and then **it stays resident** (the server keeps the same SQLite database open, so re-opening it per call means re-opening the database per call);
- **The tool list is fetched dynamically**: what the first screen shows is what the server just reported (**18 tools** on this machine),
  and this repository **keeps no copy of it** — there is a self-check test in `memory_layer.rs` that watches for exactly that;
- **Three states on the first screen**: not installed / installed but not answering / connected with N tools — none of them is mistaken for another;
- **End-to-end tests**: a real pipe and a fake MCP server, covering the handshake, the tool list, the call round trip, the server's error, and **that the process really is killed**.

**That loop is closed (2026-11-12, the M2 wrap-up)**: "put the context into the model request →
write the answer back with `repotory_handoff`" is wired on both ends — see the wrap-up notes in
Phase 2.
The policy for "degrade to plain chat when the connection fails" is **settled** (see "Open questions" item 3
in [product.md](product.md)): **the chat continues and a banner says so out loud** — when the memory layer
cannot be reached the chat still works, but the interface has to say "this turn has no memory", and
**a failed context assembly must never be swallowed**.

## Phase 2: the smallest usable chat shell (1–2 weeks) — done

- A simple chat interface;
- A Rust backend that proxies the model API;
- Streaming output;
- **Model providers are configurable**: anything that conforms to the OpenAI-compatible API works;
- Attach the current repository path;
- Attach the recent git diff;
- Attach context retrieved from Cinder;
- Every model request goes through Rust; no port is exposed to the frontend.

Goal: open the copilot, pick a repository, talk to a model about the project.

**Progress so far**: **the chat loop works and the model entry is open**.

- **The provider configuration layer** (`src-tauri/src/providers.rs`): a provider is "a base URL".
  The configuration lives in `providers.json` in the app config directory, and the **API key lives in
  `secrets.json` beside it, created `0600`** — the config file holds only whether a key exists. Not the
  OS credential store: early builds were ad-hoc signed, so a keychain ACL had no signature to bind to
  and "always allow" had to be re-answered on every build (the v0.1.7 decision; the reasoning is the header
  comment of `src/providers.rs`); the release pipeline signs with a real Developer ID now, and the file stays;
- **The OpenAI-compatible client** (`src-tauri/src/llm.rs`): **there is exactly one client in the
  code**. OpenRouter, OpenAI, DeepSeek, SiliconFlow, vLLM, LM Studio and Ollama's `/v1` surface all
  speak the same thing, so adding a vendor is a configuration change rather than a code change;
  **a local Ollama takes the same road** — "local model" and "hosted model" are not two kinds of thing;
- **Fetching the model list**: the list comes from the server, **this repository keeps no copy**;
- **Testing the connection**: a real minimal request, which proves the key, the endpoint and the model
  all work — pinging the port proves none of them;
- **Streaming chat**: `tauri::ipc::Channel` pushes the deltas to the frontend, so the answer appears
  while it is written;
- **The proxy rule**: loopback is reached directly, everything else goes through `HTTPS_PROXY` /
  `HTTP_PROXY` (and `NO_PROXY` is honoured).

**The last loop is wired (2026-11-12)**:
- **Diff injection** (`src-tauri/src/git.rs`): a thread with a repository scope runs
  `git --no-pager diff --stat` plus a patch excerpt at generation time, into the system prompt —
  a fixed argv, no shell, byte caps and a timeout watchdog; a clean tree stays **silent**, a
  truncated one **says so** (the same no-silent-degradation discipline). This is not Phase 3's
  tool-execution layer: it shares the discipline, not the surface.
- **The answer writes back with `repotory_handoff`**: once the assistant reply is durable in
  Cinder, Warden writes an ADR-0054 milestone checkpoint itself (`agent=warden`, attributed by
  `path`, the exchange as the summary, and the SAME diff snapshot as the unfinished work under
  `next_steps`). It is Warden's own capability binding and deliberately **not on the model's
  tool face** — a model that could append would double-write, and the same logic covers this
  write. A skipped or failed writeback is recorded in `handoff-audit.jsonl`
  (`written` / `failed` / `skipped`) and never turns a saved reply into a failed send;
  a replay does not re-write the checkpoint.
- The layered policy is unchanged ("open question" item 5 in [product.md](product.md)):
  `handoff` / `scan` are written automatically, while **durable knowledge
  (`notes_create` / `notes_update` / `notes_organize`) needs a human confirmation first**.
  What that confirmation looks like is open question 7 — **decided and landed with Phase 6**
  (hard interception before the call, an editable in-conversation card, a separate append-only
  audit, and refuse-by-default on timeout).

**The memory briefing is prefetched at the start of a turn (2026-11-25)**: `repotory_context` was
always on the tool face, but the model called it only when it thought to — so "what was I doing here
last time" was answered from the diff alone on most turns. A repository-scoped thread now fetches the
briefing once before generation, in parallel with the git diff (two independent reads; the first token
does not pay both latencies), and puts it in the system prompt: 2400 characters, and it says so when
truncated. When the fetch fails it is **not swallowed**: the prompt states that this turn has no memory
and that the diff must not be passed off as one; the chat itself still runs (product.md open question 3).

## Phase 2.5: finding the repositories itself (1 week) — done

The copilot goes from "one front end of Cinder" to "an independent robot on this machine".

- **It walks the disk itself**: git repositories under the roots the user configured
  (a `.git` *directory* counts; a worktree's `.git` *file* does not), **without going
  through Cinder's scanner and without reading its database**;
- **A list, and the user decides**: the repositories are listed, and the user says which
  ones are theirs;
- **Follow or dismiss**: two answers. "Follow" means "this is my work"; "dismiss" means
  "stop asking". **A dismissed repository never surfaces again** — otherwise saying "no"
  once would still be asked a second time;
- **A bubble for new repositories**: one repository at a time (five cards at once is a
  form, not a question). The bubble slides down from the top of the window;
  **and that is the only channel** — no system notification, no notification action
  (see engineering gap 2);
- **It keeps looking while nobody is looking**: the scan runs every five minutes even
  with the window closed. That is what makes it a robot rather than a report.

**The watchlist is the copilot's own** (`repos.json` in the app config directory) and
**does not go into Cinder's database**: the writer of `projects.is_starred` there is the
desktop app (desktop-only), and there is no MCP twin for it — **sharing it would mean
changing the main repository, which is not a copilot's job**.

**Not done**: git metadata (branch, last commit). The list carries names and paths for now.
**Done (2026-11-12, the M2 wrap-up)**: feeding a repository into a model request — the thread's
repository path and the uncommitted diff excerpt ride in the system prompt, and the saved reply
writes a milestone handoff (see the Phase 2 wrap-up notes).

## Phase 3: the tool execution layer (2–3 weeks) — both halves wired (2026-11-13)

Whitelisted tools first:

`git status` · `git diff` · `git log` · `git branch` · `git show` · `ls / tree` · `cat / head / grep` · `npm run build` · `cargo test` · `mysql -e` (read-only first)

Execution rules:

- every write needs confirmation;
- every command is shown in full;
- every output can be collapsed;
- dangerous commands are blocked by default;
- every run is recorded in a local log.

No fully automatic Agent in this phase — human-in-the-loop first.

**Current state: the read-only half has landed** (`src-tauri/src/exec.rs`). The whitelist is eight
`warden_*` tools — `git status` / `diff` / `log` / `branch` / `show`, directory listing, file
reading and grep. They are **reads, so they need no confirmation and can ship ahead of the
confirmation step**. Four rules:

- **Fixed argv, never a shell**: the model supplies VALUES (paths, a rev, a pattern), never flags.
  A leading `-`, an absolute path, `..` traversal, a revision range or an `@{...}` query is refused
  before anything runs, with the reason;
- **Confined to the conversation's repository**: the child's cwd IS the repository; file reads
  canonicalize and re-check containment, so a symlink pointing outside is refused, not read;
- **Bounded and killable**: the same `run_confined` runner as the diff injection (byte caps, a 5s
  watchdog, the child really killed) — a wedged command degrades to a tool error, never a frozen
  conversation;
- **Every execution is audited**: `exec-audit.jsonl` (app config directory, 0600, JSONL) records
  time, repository, tool, the **full argv**, exit code, bytes and truncation;
- **The complete command reaches the UI**: `ToolEvent` carries `command`, so the chip shows the
  line that really ran.

**The write/build half is wired too (same day)** — a confirmation gate over four tools:
`warden_git_add` · `warden_git_commit` · `warden_npm_build` · `warden_cargo_test`.

- **Plan, ask, then run**: the card shows the command `plan_write` computed, and execution goes
  through the same planner — **the string on the card and the string that runs have one source**,
  so "what you approved" and "what ran" cannot diverge;
- **No answer means no**: the card counts down (180s) and a timeout REFUSES; it is never an
  implicit yes. The model is told which happened — "nobody answered" and "the user refused" lead
  to different next steps;
- **An approval covers one command once**: decisions live in memory keyed by card id and are
  dropped when the turn ends. There is no persisted allowlist and no "always allow";
- **Write tools run confined too**: the same `run_confined_within`, with a longer leash (300s)
  and a larger output cap (16 KB);
- Refusals and approvals both land in the same `exec-audit.jsonl`.

**"Every output can be collapsed" has landed (same day)**: the tool line is a `<details>`, and
expanding it shows the exact text the model received — **not a re-run**, because running the same
command again could return something different and the panel would then be lying about what
happened. Collapsed it shows a one-line summary (ellipsised); the body is height-capped, so no
output length can push the composer away, and a re-render does not close a panel the user opened.

**Not done**: arbitrary commands (`mysql -e`, any other shell) stay off the face — the whitelist
is exactly four write tools and eight read tools.

## Phase 4: the memory panels (1–2 weeks) — done (2026-11-13)

Three panels:

- **Current context**: the current repository, branch, recent diff, injected memory;
- **Approved knowledge**: a read-only view over `repotory_wiki_search` (**pages awaiting approval are
  invisible to the copilot — that is the workbench's business**, see
  [product.md, open question 2](product.md#2-phase-4s-approve--reject-collides-with-adr-0015s-human-gate-resolved-option-c));
- **Cross-session memory**: last session's conclusions, handoff summary, tasks that can continue.

**Landed** (`src-tauri/src/panels.rs` plus a "memory" page in the main window):

- **Each panel reports its own failure.** When the memory layer is down, only the two Cinder panels
  say so; the local context panel stays fully readable. The price of one combined payload is that a
  single dead optional dependency blanks a screen full of working facts.
- **The context panel is not a Cinder fact**: repository path, branch
  (`git rev-parse --abbrev-ref`) and `git diff --stat` come from this machine's working tree. A
  clean tree says **"the working tree is clean"** rather than showing a blank.
- **Approved knowledge** calls `repotory_wiki_search` with an EMPTY query — the browse feed the
  server's own docs describe, not a failed search. Pages with `project_id == 0` are labelled
  **global** (ADR-0031), because that scope is a fact the reader must see.
- **Cross-session memory** is `repotory_context`'s briefing verbatim (the last handoff leads it),
  shown as plain text: this client has no Markdown renderer, and half-rendering untrusted prose
  would be worse than showing it as it is.
- **A changed shape is an error, never an empty list**: a non-array answer reports "unexpected
  shape" instead of "no approved pages yet" — telling someone their knowledge store is empty when
  it is not is the worse failure.

**No approve / reject button exists here, and none will**: the MCP face this page reads through has
no such tools.

This is the phase that separates the copilot from a plain chat tool. **The panels are read-only** —
approving always happens in the Cinder Desktop app.

## Phase 5: local model management (1–2 weeks) — done (2026-11-13)

- Detect whether Ollama is installed;
- Installation guidance when it is not;
- Pull the default model automatically;
- Switch models;
- Show model state, latency, VRAM/RAM usage;
- Offline-mode hints.

**Landed** (`src-tauri/src/local_models.rs` plus a "local model" card under Settings → 连接):

- **Four states kept apart**: not installed / installed but not running / running without the
  default model / ready. This separation is the reason the card exists — reporting "installed but
  not running" as "not installed" sends the user to download something they already have.
- **One actionable sentence per state**: `ollama serve` or `ollama pull qwen3:8b`, worded by state,
  with a unit test guarding the wording — it is the only thing a stuck user reads before giving up.
- **No branch for Ollama**: every decision is "does this base URL answer", identical for local and
  hosted. The one place that touches the native API is "pull the default model" — downloading a
  model is not in the OpenAI-compatible surface, and a hosted provider's models already exist. Its
  URL is derived from the configured base URL (`/v1` → `/api/pull`), not a second hardcoded host.
- **The probe gets a 2-second budget**: a local endpoint either answers at once or is not running,
  and a long wait would stall the first screen for a service the user may not have installed.
- **Latency is shown**: on a local model it is the number the user actually feels.
- **Pull turns the button into the progress state**: a multi-gigabyte download with no feedback is
  minutes of silence.

**Not done**: VRAM / memory usage (Ollama's `/api/ps` only reports resident models; real VRAM
readings need platform-specific interfaces, which would break the no-vendor-branch rule), and an
offline-mode notice (a local model is offline by nature; "the hosted provider is unreachable" is a
provider-layer error classification — product.md open question 8).

llama.cpp / MLX would arrive through the same "one base URL" route — **never a per-vendor branch**:
a local provider and a remote provider are the same thing. The `model_backends.rs` registry was
deleted in Phase 2 (see "Phase 0 decisions" in [product.md](product.md)).

## Phase 6: distribution and shipping (1–2 weeks) — in progress

- ~~macOS dmg packaging~~ — already produced by the release workflow (since v0.2.0: dmg / app.tar.gz / msi / exe / deb / rpm / AppImage);
- **Optional Homebrew cask** — pending. A cask belongs in a separate tap repo (this repo produces binaries only, no tap);
- **App Store build** — undecided. Store review constrains a resident tray app with a local model, and a
  model-less default has to point at Ollama; current releases ship via Releases, not the Store;
- ~~A `repotory-agent init` one-shot initializer~~ — landed (2026-11-13): checks config / memory layer /
  local model one by one, `✓` fine, `!` worth attention (does not block), `✗` needs fixing, and the exit
  code is non-zero only on a `✗`. It reuses the GUI's real paths (`config_or_default` for the default
  config, `memory_layer::status` for the handshake, `local_models::probe` for the model) — no second
  initialization logic;
- ~~A README that says it plainly: the copilot is the entry point, Cinder is the memory, MCP is the open protocol~~ — long written;
- ~~**The version coupling written down**~~ — landed: both READMEs add a "version coupling" section.
  **Read the "memory layer vX.Y.Z" on the first screen, not the build number** — that contract version
  answers "did the tool surface change", warns across a major, and never hard-blocks.
- ~~**The human confirmation for durable-knowledge writes** ([product.md](product.md) open question 7)~~ —
  landed: `notes_create` / `notes_update` / `notes_organize` go through a **hard interception before the
  call** in an in-conversation card with **editable arguments** (partial agreement: approve a revision),
  written to a separate append-only `knowledge-audit.jsonl` (who, when, which tool, which arguments,
  whether revised), and **refuse by default on timeout / closed window** (fail-closed) — never in the
  retrieval layer.
- ~~**Errors collapsed to a structured type** ([product.md](product.md) open question 8, option 2)~~ —
  landed: a `thiserror` enum internally, a stable `{ code, message, data? }` serialised at the IPC
  boundary, unknown errors falling back to `INTERNAL_ERROR`, the frontend branching on `code`
  (`errorHint`), and one `tracing` event at the boundary carrying `code` / `provider` / `thread`.

## Milestones

| Milestone | Done when | State |
|---|---|---|
| M1 | It can call Cinder MCP | done (Phase 1) |
| M1.5 | **It can find the repositories itself and let the user say which ones matter** | **done (Phase 2.5)** |
| M2 | It can talk to a model about the current repository | done (2026-11-12: the chat loop, the system prompt, the read-only tool face, diff injection and the handoff write-back are all wired) |
| M3 | It can safely run Git / Shell commands | in progress (eight read tools + four write tools, the write side behind a confirmation card; audit log, full-command display and a collapsible output panel are in place; arbitrary shell is not) |
| M4 | It can see and manage cross-session memory | done (three read-only panels; "manage" happens in Cinder Desktop — the gate is not here) |
| M5 | It installs and initializes in one step | in progress (four-state local-model detection, install/start advice and one-click pull of the default model have landed; installing the whole app and `init` belong to Phase 6) |
| M6 | It ships as a standalone product | not started |

## Engineering gaps (outside the milestones, 2026-11-11 review)

These three belong to no phase, yet all of them block "releasable". Close them against the
acceptance criteria; no new process.

### 1. Frontend state-machine tests — closed (2026-11-12, option 1 of "open question 6")

- **Problem**: `npm run build` is `tsc` only; none of the three CI gates runs a frontend test.
- **Impact**: `src/chat.ts`'s revision dropping, concurrency, IME guard and draft retention are
  hand-tested; one change to the chat flow can regress them.
- **Acceptance**: land the choice from "open question 6" in [product.md](product.md) and wire it into CI.
- **How it was closed**: the four decisions were extracted to `src/chat-state.ts` as pure functions,
  and `chat.ts` calls them — so the tests exercise the production path, not a copy that can drift.
  vitest cases cover all four acceptance paths (`src/chat-state.test.ts`, `npm run test:fe`), and CI
  gained a `frontend-test` job. The DOM bindings and the `Channel` transport are deliberately
  untested; see the reasoning in open question 6.

### 2. System notification: promised in docs, absent in code — closed (2026-11-12, the "remove" side)

- **Problem**: Phase 2.5 and the README promised "when the window is in the background it becomes a
  system notification" (corrected 2026-11-11), but `builder()` (`src-tauri/src/lib.rs`) registers
  only opener and global-shortcut; `tauri-plugin-notification` sits in `Cargo.toml` with no
  `.plugin(...)`, no capability and no call site. The scan-payload test asserts the opposite: no
  announcement channel.
- **Impact**: a dependency carried for nothing (bundle size, permission audit) and a wake-up path
  the docs promise but the app cannot deliver.
- **Acceptance**: pick one — remove the dependency and its rationale comment, or add registration,
  permission and a test and restore the docs; docs and code in the same commit.
- **How it was closed**: the docs and the tests both stand on "no system notification" — the
  in-window bubble is the only channel — so removing the dependency is the fix that matches the
  product decision. `tauri-plugin-notification` is gone from `Cargo.toml` together with its
  rationale comment, replaced by a comment explaining why it is absent; `Cargo.lock` follows.
  If a notification path is ever built: registration, capability, test and restored docs, all in
  the same commit.

### 3. Put macOS in CI — closed (2026-11-12)

- **Problem**: the Rust gates run on `ubuntu-latest`; the tray (`muda` main thread), the Accessory
  policy, the template icon and `tauri build` packaging only mean anything on macOS.
- **Impact**: pre-release verification is manual, and "is the tray there" is self-reported through
  `tray.installed` only.
- **Acceptance**: a macOS CI job (fmt + clippy + test + `tauri build --debug` smoke) whose failure
  says whether compile, tests or packaging broke; signing not required.
- **How it was closed**: `ci.yml` gained a `rust-macos` job (`macos-14`): fmt / clippy / test run
  the same commands as the Ubuntu job, plus a packaging smoke, `tauri build --debug --bundles app`
  — four steps, one concern each, so a red run says whether compilation, tests or packaging broke.
  The smoke builds the `.app` only, not the dmg: `hdiutil` needs disk-image privileges the runner
  may or may not grant, and that flakiness would make the gate untrustworthy while proving nothing
  the `.app` does not (same binary, icon ladder and plist inputs). No signing secrets are passed,
  so Tauri falls back to ad-hoc signing — enough to show the packaging graph resolves. Signing,
  notarisation and the dmg stay where they were: the tag-triggered release workflow.

### 4. Zero milestone handoffs written back by Warden on this machine: unscoped threads skip
silently, failures go to stderr only (2026-11-16 read-only review)

- **Problem**: the shared store holds 10 warden threads with an empty `path` (unscoped) and 132
  warden messages (116 user / 16 assistant), yet **zero** handoff notes with `milestone=true` /
  `agent=warden`. The write-back chain added at the Phase 2 finish (`write_handoff` in
  `src-tauri/src/conversations.rs`) has left no record on this machine.
- **Cause 1: scope is fixed at thread creation and never re-attached (re-attach chain landed in this batch)**.
  `create` persists `path` (`conversations.rs:688/713`); at generation time the scope is read back
  only from the server thread record (`conversations.rs:1209`). The frontend repo select was locked
  for an existing thread / a thread with messages / a busy reply (`contextSelect.disabled` in
  `src/chat.ts`), and **there was no operation to update an existing thread's path** — send first
  (select left empty), pick the repo afterwards, and the thread stays unscoped forever: neither
  the repo tool face (`warden_*`) nor the milestone handoff attaches. This batch lands the chain:
  Cinder's `repotory_chat` gains a `set_path` operation (writerapi catalogue `chat.set_path` +
  service `SetChatThreadPath` + MCP + tests; `CoreVersion` 2.2.0 → 2.3.0 minor, tool count still
  25); the Warden backend adds a `conversation_set_path` command, and the frontend unlocks the
  select for an existing idle thread (no messages, not busy) — switching persists immediately,
  the read-back thread scope wins on success, and a failure reverts to the previous scope
  without claiming it landed. On 2026-11-17 the unlock dropped the empty-thread requirement:
  `contextEditable` no longer demands `messageCount === 0` (only `!busy`), so an idle thread
  that already carries messages can also be re-attached or cleared — the scope is read at
  generation time, so re-attaching only shapes which checkpoint the NEXT reply earns, and
  both servers (`SetChatThreadPath` / `set_path`) never had a message-count guard. The
  legacy unscoped threads can now be fixed from the UI alone, no Cinder MCP detour.
  **Since 2026-11-19 (`d7dc118`) the scope selector moved out of the chat composer into the
  topic panel**: opening the panel runs `syncContext`, an idle topic can be re-attached or
  cleared, and it is locked while generating — same capability, no longer taking the most
  prominent spot on every message. On the
  root cause: both ends of the create chain were re-checked with no drop point for the
  picked path (the frontend create call carries `topic.path` straight through), so the
  likely cause is "no repo picked at the time" — the old UI locked the select once the
  first message landed; a real-machine check remains the final confirmation.
- **Cause 2: both skip and failure were invisible (closed in this batch)**. When `scope` was
  None, `write_handoff` was skipped outright with no record; a write-back failure went only to
  `eprintln!` — no audit jsonl, no UI signal. This cut against open question 3 in
  [product.md](product.md): "context assembly failure must never be silent". This batch adds a
  third append-only audit, `handoff-audit.jsonl` (same family as `exec-audit.jsonl` /
  `knowledge-audit.jsonl`, 0600): a successful write-back records `written`, a failure records
  `failed` (with the error), an unscoped skip records `skipped` (reason `no repository scope`).
  The composer chip flags a shared thread without a repository: "未挂仓库，不写交接". The
  skip reason splits `no repository scope` (thread has no repository) from `tool face unavailable`
  (the tool face came back empty). A 2026-11-17 re-review closed one more hole in the same
  family: the resend after a FAILED persist ran the cached-attempt branch with `scope` /
  `thread_path` both None, so the checkpoint was skipped and the audit mislabelled it
  `no repository scope` — Attempt now carries the generation's scope, and the resend that
  finally makes the reply durable writes the handoff as usual
  (`a_retried_save_still_earns_its_checkpoint`); a replay of an already-durable reply still
  never re-writes (the attempt is forgotten, the preamble returns the saved answer). The
  checkpoint's `changes` section was filled in the same day: the diff now yields one
  `<file> +<added> -<deleted>` line per changed file (capped at the server's 20 items) while
  `next_steps` keeps the diff excerpt, so the summary no longer carries all the information.
- **Impact**: Cause 2 makes the missing handoff visible and traceable; the Cause 1 re-attach
  chain landed in this batch, and since 2026-11-17 the frontend unlock covers idle threads
  with messages too — legacy unscoped threads get fixed from the UI, one manual attach each.
  The root cause of the 10 empty local thread paths: code-level re-check found no drop point
  on either end, so "no repo picked at the time" is the likely cause, with a real-machine
  check as the final confirmation.
- **Acceptance / decisions to make**: ① determine the real cause of the empty local thread paths
  (not picked vs picked-but-not-attached) — still pending a real-machine check; ② unscoped
  status-bar note — landed (`savedThreadLabel`); ③ skipped/failed write-backs to a local
  append-only audit — landed (`handoff-audit.jsonl`); ④ a repo-scoped thread, after the answer is
  persisted, produces a handoff with `milestone=true`, `agent=warden` in the store — the chain
  already works when a scope exists; ⑤ the re-attach endpoint (Cinder `set_path` + Warden command
  + frontend unlock-and-persist) — landed (`CoreVersion` 2.3.0 minor); historical unscoped
  threads are not retroactively re-scoped and need a manual attach.

## The trade-off

Do not turn the copilot into a "full IDE" on day one. Make it a good local assistant first: open it and chat about the project, see the memory, run commands safely, continue where the last session stopped. Once that path works, consider Claude Code, Cursor, VS Code and JetBrains — or turning it into a more general local Agent platform.

**The tray is in place** (ADR-0047 decision 5): it is the carrier of "close the workbench and
an assistant is still there". The tray icon is the copilot's wake-up entry — click it to bring the
window back, right-click for the menu (Show / Quit).
**Closing a window hides it; only Quit in the tray exits**: `on_window_event` does
`prevent_close` + hide on `CloseRequested`, keeping both webviews and their in-flight chat tasks
alive — the red button must not cut off an answer (consistent with "the resident shape" in [product.md](product.md)).
**⌥ Space is registered** (`SHORTCUT` in `src-tauri/src/tray.rs`), and **the always-visible companion
window has landed too**; **the exact shape is still decided by user feedback**.

## 2026-12-29 Independent chat experience roadmap (Warden only)

> Status: W1 and W2 landed (2026-12-29). Scope: Warden repository only (Tauri v2 + Rust + vanilla TypeScript + single `styles.css`).
> Warden is the **assistant**: it consumes memory through a read-only MCP allowlist, never touches the database directly, does not approve pages, and does not import or execute external Skills.
> This section lists Warden's own work only; it does not carry requirements from any other project.

### W1 · Chat feedback and process rows

| # | Todo | Acceptance |
|---|---|---|
| 1 | Upgrade `src/chat.ts`'s one-line tool status (`calling … / ✓ done / failed`) into a collapsible process row: argument summary, status chip, error verdict, expanded-body layout | Multi-step tool calls are visible and traceable; failures are never swallowed |
| 2 | Break the silent pre-first-token wait into visible stages (gathering context → waiting for the model → slow-response hint with a model-switch exit → generating) | Keep Warden's existing 60s / 180s timeout policy; improve feedback only |
| 3 | Add a "switch model / retry" shortcut to error states | No need to retype after a failure |

### W2 · Settings appearance and language groups (landed)

| # | Todo | Acceptance |
|---|---|---|
| 4 | Restructure the existing General settings tab into four grouped segmented controls — palette / mode / density / language (no new Settings page was needed) | Warden's own compact vertical grouping, without copying the workbench's two-column shell |
| 5 | Add `data-palette` (Nightwatch Teal / Graphite Blue), `data-density` (comfortable / compact), and three-state mode buttons; `public/prepaint.js` applies them before paint, `localStorage` persists and syncs across windows | Aligned with `styles.css` family tokens; no React / CSS Modules / i18next; the language group honestly states Chinese-only instead of showing a half-translated switch |
| 6 | Keep the macOS layered icon pipeline driven by `scripts/apply-macos-app-icon.sh` | Continue this repo's icon contract (all-PNG icns + `AppIcon.icon` + `Assets.car`) |

### Explicitly out of scope (W1/W2 scope)

- Do not import external zip Skills, execute bundled scripts, or generate review reports inside Warden — that is workbench territory, not this product. Under direction B, "execution ownership" covers only Warden's own local tools and confirmation cards, never a copy of Cinder's zip import runtime.
- Do not add approval or knowledge-governance entries — the memory-layer MCP allowlist structurally excludes approval tools.
- Until direction B lands, do not change the memory-layer MCP tool surface or contract version.

## 2026-12-30 Independent personal agent architecture (direction B)

> Status: Accepted (2026-12-30), B1, B2 and B3 landed. Scope: Warden repository only.
> Positioning upgrade: from "Cinder's copilot" to an **independent personal agent on desktop** — Warden owns its conversations and execution; Cinder becomes an **optional memory source**, no longer the foundation.
> In the previous section, "do not change the memory-layer MCP contract" is superseded by this section once B lands; all other boundaries stay.

### Architecture boundary

| Area | Owned by Warden | Optional external plugin |
|---|---|---|
| Conversation threads & messages | Local store, single source of truth (including `path` repository scope, title, timestamps, source tags) | Optional sync to shared memory (`repotory_chat` becomes an adapter) |
| Memory & context | Local chat history, watchlist (`repos.json`), local read-only tool results | One `MemoryProvider` implementation: Cinder MCP (read-only 16 tools); other sources possible later |
| Execution & governance | Provider management, 13 `warden_*` tool allowlist, command confirmation cards, three audit logs | None |
| Launch & first screen | Boots and works fully without Cinder | When disconnected, status bar says "local-only mode" and no longer shows an external contract version |

### B1 · Reclaim conversation ownership (landed)

| # | Todo | Acceptance |
|---|---|---|
| 1 | Warden's local store holds topics and messages (including `path` repository scope, title, timestamps, source tags), alongside `repos.json` | Shared topics no longer require `repotory_chat`; `set_path` no longer triggers cross-repo contract bumps |
| 2 | `repotory_chat` becomes an optional sync adapter: sync only when Cinder is connected; failure is audited, never blocks chat | Chat, history and repository scope all work without `repotory-mcp` installed |
| 3 | Migrate existing shared topics: on first launch, read Cinder's topics into the local store once, without writing back | No history lost on upgrade, no forked second copy |

### B2 · `MemoryProvider` abstraction and startup degradation (landed)

| # | Todo | Acceptance |
|---|---|---|
| 4 | Define `MemoryProvider` trait: context summary, memory search, metrics, handoff; `CinderMcpProvider` is the first implementation | Business code calls the trait, not MCP tool names directly |
| 5 | `init.rs` switches from "requires `repotory-mcp`" to "probe optional provider"; the first screen no longer reports Cinder's contract version | Boots without Cinder, status bar honestly states "local-only mode" |
| 6 | The memory section of the system prompt is assembled according to provider availability; absence is stated explicitly rather than silently omitted | Consistent with product.md's "never silently drop context assembly failures" |

### B3 · Execution and skill ownership (landed)

| # | Todo | Acceptance |
|---|---|---|
| 7 | Build Warden's own skill/flow execution surface on top of the existing tool allowlist and confirmation cards (local format, no copy of Cinder's zip import runtime) | Reuses the existing approval gate and exec/knowledge/handoff audits, no second permission model |
| 8 | Clarify division of labour: Cinder owns memory and governance, Warden owns execution and personal conversations | Neither product duplicates the other's importer or approval UI |

### Unchanged

- The pet remains a light, always-awake robot with no sleeping state; 0.6.0's Markdown rendering, DSH-aligned typography, four appearance groups and companion window all stay.
- Approval stays with the human: local tools keep the allowlist plus pre-call confirmation cards, not loosened by independence.
- Icon pipeline and release conventions stay as they are.

# Quiz articles: TOML notes + quizzes on Nostr

BlueNostr supports interactive study articles authored as a single TOML
file: Markdown note sections plus single- and multiple-choice quizzes.
Uploading one
publishes it to Nostr in two events; anyone — **no account needed** — can
then open, read, and play it. Logging in is only required to publish.

## How it works

```
author TOML ──parse + validate──┬─► kind 30011 event (raw TOML, d = slug)
                                └─► kind 2318 NIP-23 article (rendered notes,
                                    a-tag → the TOML event)
reader: /quiz/:npub/:slug ──fetch kind 30011──► re-validate ──► sanitize ──► render + play
```

1. **Author** opens **Upload quiz** (nav → `/quiz/upload`), picks a `.toml`
   file or pastes TOML, sees a live preview with inline validation errors,
   and publishes. Publishing while logged out redirects to Login/Unlock and
   returns afterwards.
2. **Two events** are signed with the author's keys and sent to the default
   relays (`relay.damus.io`, `nos.lol`, `relay.primal.net`):
   - **kind 30011** (parameterized replaceable) — content is the raw TOML,
     `d` tag = slug. Re-uploading the same slug replaces it.
   - **kind 2318** (NIP-23 long-form article) — the sections as Markdown for
     compatibility with other Nostr clients, plus an `a` tag referencing
     the TOML event (`30011:<author_pubkey_hex>:<slug>`).
3. **Readers** open `/quiz/<npub>/<slug>`. With no session, an ephemeral-keys
   client fetches the TOML from the relays; if logged in, the session client
   is reused. The TOML is validated again (relay content is untrusted) and
   all HTML is sanitized before rendering.

   Desktop/mobile have no URL bar, so in-app navigation goes through the
   **Quizzes** page (`/quizzes`, in the nav): the *Open a quiz* form accepts
   a pasted `/quiz/<npub>/<slug>` link or an npub + slug pair (works
   logged-out), and when logged in it also lists *My quizzes* — your
   published articles fetched from the relays — each linking into the
   viewer. All in-app navigation uses Dioxus `Link` routing, so it works
   identically on web, desktop, and mobile.

Routes:

| Route | Who | Purpose |
|---|---|---|
| `/quizzes` | anyone; login to list your own | Quiz library: open a quiz by link/npub+slug, browse your published quizzes |
| `/quiz/upload` | anyone (preview); login to publish | Author + preview + publish a quiz TOML |
| `/quiz/:npub/:slug` | anyone, no login | Read sections and play quizzes |
| `/quiz/:npub/:slug/study-notes` | anyone, no login | View only the sections' `study_short_notes` (Markdown + LaTeX); PDF download on desktop/mobile |

## TOML format

```toml
[article]
title = "Understanding Newton's Laws"
slug = "newtons-laws"
author = "Amiya"
subject = "Physics"
level = "Class 9"
language = "en"
version = 1

[[sections]]
title = "Introduction"

short_notes = '''
- Newton's laws explain how objects move.
- Motion depends on the forces acting on an object.
- Force can change an object's speed or direction.
'''

markdown = '''
# Newton's Laws of Motion

Newton's laws explain how objects move
and how forces affect their motion.

Motion depends on the forces acting on an object.
'''

study_short_notes = '''
Key idea: $F = ma$, where $F$ is the net force,
$m$ is the mass, and $a$ is the acceleration.
'''



[[quizzes]]
id = "intro-quiz-1"
title = "Understanding Inertia"
type = "single_choice"

[[quizzes.questions]]
id = "q1"
question = '''What happens when no external force acts on an object?'''
options = [
    '''It always stops''',
    '''It maintains its state of motion''',
    '''It accelerates''',
    '''It changes direction'''
]
answer = 1
introduction = '''Short markdown introduction at top of quiz'''
explanation = '''This is Newton's first law of motion written in markdown'''

[[quizzes.questions]]
id = "q2"
question = '''What happens when no external force acts on an object?'''
options = [
    '''It always stops''',
    '''It maintains its state of motion''',
    '''It accelerates''',
    '''It changes direction'''
]
answer = 1
introduction = '''Short markdown introduction at top of quiz'''
explanation = '''This is Newton's first law of motion written in markdown'''

[[quizzes]]
id = "intro-quiz-2"
title = "Forces Around You"
type = "multiple_choice"

[[quizzes.questions]]
id = "q2"
question = '''Which of the following are forces?'''
options = [
    '''Gravity''',
    '''Temperature''',
    '''Friction''',
    '''Colour'''
]
answer = [0, 2]
introduction = '''**Select all that apply.**'''
explanation = '''Gravity pulls objects toward Earth and friction opposes motion — both are forces. Temperature measures heat, and colour is a property of light, not a force.'''


[[quizzes]]
id = "intro-quiz-3"
title = "Understanding Newton's First Law"
type = "short_question"

[[quizzes.questions]]
id = "q1"
question = '''Why does a passenger move forward when a moving bus suddenly stops?'''

introduction = '''
Think about Newton's first law of motion
and the concept of inertia.
'''

expected_answer = '''
When a moving bus suddenly stops, the passenger's
body tends to continue moving forward due to inertia.
The lower part of the body stops with the bus,
but the upper part continues moving forward.
'''

explanation = '''
This happens because of Newton's first law.
An object in motion tends to remain in motion
unless acted upon by an external force.
'''


[[sections]]
title = "First Law"
markdown = '''
## Law of Inertia

An object remains at rest or in uniform
motion unless acted upon by an external force.
'''

[[quizzes]]
id = "firstlaw-quiz-1"
title = "Understanding Inertia"
type = "single_choice"

[[quizzes.questions]]
id = "q1"
question = '''What happens when no external force acts on an object?'''
options = [
    '''It always stops''',
    '''It maintains its state of motion''',
    '''It accelerates''',
    '''It changes direction'''
]
answer = 1
introduction = '''Short markdown introduction at top of quiz'''
explanation = '''This is Newton's first law of motion written in markdown'''

[[quizzes.questions]]
id = "q2"
question = '''What happens when no external force acts on an object?'''
options = [
    '''It always stops''',
    '''It maintains its state of motion''',
    '''It accelerates''',
    '''It changes direction'''
]
answer = 1
introduction = '''Short markdown introduction at top of quiz'''
explanation = '''This is Newton's first law of motion written in markdown'''

[[quizzes]]
id = "firstlaw-quiz-2"
title = "Forces Around You"
type = "multiple_choice"

[[quizzes.questions]]
id = "q2"
question = '''Which of the following are forces?'''
options = [
    '''Gravity''',
    '''Temperature''',
    '''Friction''',
    '''Colour'''
]
answer = [0, 2]
introduction = '''**Select all that apply.**'''
explanation = '''Gravity pulls objects toward Earth and friction opposes motion — both are forces. Temperature measures heat, and colour is a property of light, not a force.'''


[[quizzes]]
id = "firstlaw-quiz-3"
title = "Understanding Newton's First Law"
type = "short_question"

[[quizzes.questions]]
id = "q1"
question = '''Why does a passenger move forward when a moving bus suddenly stops?'''

introduction = '''
Think about Newton's first law of motion
and the concept of inertia.
'''

expected_answer = '''
When a moving bus suddenly stops, the passenger's
body tends to continue moving forward due to inertia.
The lower part of the body stops with the bus,
but the upper part continues moving forward.
'''

explanation = '''
This happens because of Newton's first law.
An object in motion tends to remain in motion
unless acted upon by an external force.
'''

```

### `[article]`

| Field | Required | Notes |
|---|---|---|
| `title` | yes | Article title |
| `slug` | yes | URL/identity: lowercase letters, digits, hyphens (`newtons-laws`). Used as the `d` tag and in `/quiz/:npub/:slug`. |
| `author` | yes | Display name |
| `subject` | yes | e.g. `Physics` — shown as a chip, published as a `t` tag |
| `level` | yes | e.g. `Class 9` — shown as a chip, published as a `t` tag |
| `language` | yes | e.g. `en` |
| `version` | yes | Must be `1` |

### `[[sections]]`

| Field | Required | Notes |
|---|---|---|
| `title` | yes | Section heading |
| `short_notes` | no | Short Markdown notes shown in a callout above the section body |
| `markdown` | yes | Full Markdown body (headings, lists, code fences, tables…) |
| `study_short_notes` | no | Study notes shown on a **separate** study-notes page (`/quiz/:npub/:slug/study-notes`) with Markdown + LaTeX rendering and a PDF download link on desktop/mobile (omitted from the web build to keep wasm small). Not shown in the quiz view. |
| `study_short_notes_copy` | no | Boolean (default `false`). When `true`, the section's `markdown` is used as its study notes on the study-notes page/PDF (overrides `study_short_notes`). |

### `[[quizzes]]` and `[[quizzes.questions]]`

| Field | Required | Notes |
|---|---|---|
| `id` | yes | Unique per article (quiz ids); unique per quiz (question ids) |
| `title` (quiz) | yes | Quiz heading |
| `type` (quiz) | yes | `single_choice` (one correct), `multiple_choice` (more than one correct), or `short_question` (free-form, ungraded) |
| `question` | yes | Question text |
| `options` | choice quizzes | At least 2; omit for `short_question` |
| `answer` | choice quizzes | `single_choice`: one 0-based index (`answer = 1`). `multiple_choice`: list of 0-based indexes (`answer = [0, 2]`) — every listed option is correct. Omit for `short_question` |
| `expected_answer` | `short_question` | Markdown model answer revealed by **Show answer** |
| `answer_type` | no | Optional for `short_question`: `long_text` (default) or `short_text` — selects the response field style |
| `introduction` | no | Short Markdown shown above the question |
| `explanation` | no | Markdown shown after submitting (or revealed by **Show answer** for `short_question`) |

### Validation rules

Parsing fails (with one error per line, shown inline in the upload UI) if:

- the file exceeds **256 KB** (enforced on upload *and* on download);
- `[article]` fields are missing/empty, `version != 1`, or `slug` doesn't
  match `[a-z0-9][a-z0-9-]*`;
- there are no sections and no quizzes; a section has an empty title/markdown;
- quiz/question ids are duplicated or empty; a quiz has no questions;
- `type` is not one of `single_choice`, `multiple_choice`, `short_question`;
  a choice question has fewer than 2 options;
- `answer` doesn't match the type: `single_choice` needs one index,
  `multiple_choice` needs a list (`answer = [0, 2]`);
- `answer` is empty, lists an index twice, or is out of range for `options`;
- a `short_question` question has `options`/`answer`, lacks a non-empty
  `expected_answer`, or has an `answer_type` other than `long_text` /
  `short_text`.

## Playing a quiz

- Options are **shuffled on every load**; correct answers are tracked
  through the shuffle (all of them, for `multiple_choice`).
- `single_choice`: pick one option (radio-style) and submit.
  `multiple_choice`: options are checkboxes — toggle any number
  ("Select all that apply") and submit.
- Submitting **locks** the choice: correct picks turn green, wrong picks
  red, and correct answers you missed are highlighted with a dashed green
  outline; the explanation (if any) appears. Scoring is exact-match — the
  selected set must equal the set of correct options.
- `short_question`: type a long- or short-text response (not graded), then click
  **Show answer** to reveal the expected answer and explanation as rendered
  Markdown. Short-question quizzes are excluded from progress and scoring.
- A progress line and final **score summary** (`You scored X out of Y`)
  appear across all scored questions in the article. Scores are not stored
  or posted.
- The article header includes a **Download TOML** link that downloads the
  original uploaded TOML source as `<slug>.toml`.

## Markdown rendering & security

Markdown is rendered with [comrak](https://docs.rs/comrak) (strikethrough,
autolink, tables, footnotes; `syntect` syntax highlighting with the
`base16-ocean.dark` theme) and then passed through
[ammonia](https://docs.rs/ammonia) before being injected into the page —
raw HTML in the source is escaped (`unsafe_: false`) and scripts, event
handlers, and `javascript:` URLs are stripped. Relay-supplied TOML is
re-validated before anything renders. The single rendering path is
`render_markdown` in `packages/api/src/quiz.rs`; the NIP-23 article content
is plain Markdown for other clients.

## Nostr events

**kind 30011** — the source of truth, content = raw TOML text:

```
["d", "<slug>"] ["title", "<title>"] ["t", "<subject>"] ["t", "<level>"]
```

**kind 2318** (NIP-23) — compatibility article; content = sections joined
as `# <section title>` + Markdown, with a footer noting the TOML source:

```
["d", "<slug>"] ["title", "<title>"] ["published_at", "<unix_ts>"]
["summary", "<first ~160 chars>"] ["t", "<subject>"] ["t", "<level>"]
["a", "30011:<author_pubkey_hex>:<slug>"]
```

Because kind 30011 is parameterized replaceable, publishing again with the
same slug (same author) updates the article at the same
`/quiz/<npub>/<slug>` URL.

## Code map

| File | What |
|---|---|
| `packages/api/src/quiz.rs` | TOML model, validation, Markdown→sanitized-HTML, kind 30011/2318 publish, anonymous/session fetch, option shuffle (+ unit tests) |
| `packages/ui/src/components/quiz.rs` | `Markdown`, `QuizQuestion`, `QuizBlock`, `ArticleBody` components |
| `packages/ui/src/views/quiz/home.rs` | `/quizzes` — open-by-link form + "My quizzes" library |
| `packages/ui/src/views/quiz/upload.rs` | `/quiz/upload` — file/paste input, live preview, publish flow |
| `packages/ui/src/views/quiz/viewer.rs` | `/quiz/:npub/:slug` — anonymous fetch + render |
| `packages/ui/src/components/nav.rs` | "Quizzes" + "Upload quiz" nav links (shared desktop/mobile); sun/moon theme icon toggle |
| `packages/ui/assets/styling/quiz.css` | Prose styles for comrak-produced HTML |
| `packages/web/src/main.rs` (+ desktop/mobile) | Route registrations |

## Limitations

- The `/quizzes` library lists only your own published quizzes; other
  authors' quizzes are reached via shared `/quiz/<npub>/<slug>` links or
  the *Open a quiz* form (no global discovery feed).
- Scores/attempts are session-local; nothing is published about results.

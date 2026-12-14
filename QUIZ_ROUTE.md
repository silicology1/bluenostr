In bluenostr build quiz features: Markdown notes with with quiz upload and view on nostr with dioxus.  Upload the toml file than renders notes and quizes in nostr.

It doesn't require login playing quizes, login only required for uploading the toml file. 

Publish a NIP-23 article for compatibility and attach a reference to the original TOML file. Your application downloads the TOML, validates it, and renders the interactive content.


Use

```toml
comrak = { version = "1", features = ["syntect"] }
syntect = { version = "5", default-features = false, features = [
    "parsing",
    "html",
    "regex-fancy",
    "default-themes",
    "default-syntaxes",
] }
```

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
markdown = """
# Newton's Laws of Motion

Newton's laws explain how objects move
and how forces affect their motion.

Motion depends on the forces acting on an object.
"""

[[sections]]
title = "First Law"
markdown = """
## Law of Inertia

An object remains at rest or in uniform
motion unless acted upon by an external force.
"""

[[quizzes]]
id = "quiz-1"
title = "Understanding Inertia"
type = "single_choice"


## Randomize the display answers 
[[quizzes.questions]]
id = "q1"
question = "What happens when no external force acts on an object?"
options = [
    "It always stops",
    "It maintains its state of motion",
    "It accelerates",
    "It changes direction"
]
answer = 1
introduction = """Short markdown introduction at top of quiz"""
explanation = """This is Newton's first law of motion written in markdwon"""
```

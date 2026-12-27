# Testing Website

https://bluenostr.vercel.app/

## Quiz articles

Upload a TOML file (Markdown notes + quizzes) from **Upload quiz** in the
nav (`/quizzes` also has an open-by-link form and lists your published
quizzes): it is validated and published to Nostr as a kind-30011
TOML event plus a NIP-23 article. Anyone can then read and play it at
`/quiz/<npub>/<slug>` — no account needed to play, login only to publish.
See [docs/quiz.md](docs/quiz.md) for the TOML format, validation rules,
Nostr events, and security notes.



### Serving Your App
Navigate to the platform crate of your choice:
```bash
cd web
```

and serve:

```bash
dx serve
```


```bash
tailwindcss -i ./input.css -o ./packages/ui/assets/tailwind.css --watch
```

Format
```bash
dx fmt
```

```bash
dx bundle --release
```

```bash
dx bundle --package web --release


dx bundle --package desktop  --release

dx bundle --package desktop --package-types "deb" --release

```


## Bin

Place the bin for building in file name in `desktop/Cargo.toml`

```toml
[[bin]]
name = "bluenostr"
path = "src/main.rs"
```


## OG image compression

```bash
convert og-image.png  -quality 10 og-image.jpg
```

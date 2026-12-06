# Testing Website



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


## OG image compression

```bash
convert og-image.png  -quality 10 og-image.jpg
```

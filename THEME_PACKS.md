# Ruby Client Appearance Packs

Ruby Client supports validated theme and icon packs. Packs are folders selected
through Settings → Appearance. Ruby Client copies installed packs into its
application data directory and never executes JavaScript or arbitrary scripts.

## Theme pack format

A theme pack folder must contain `theme.json`:

```json
{
  "format": "ruby-client-theme",
  "version": 1,
  "id": "example-theme",
  "name": "Example Theme",
  "tokens": {
    "--app-background": "#17191f",
    "--panel": "#22252d",
    "--panel-light": "#2b2f38",
    "--border": "#3d424d",
    "--muted": "#a7adb8",
    "--muted-light": "#d1d5dc",
    "--text": "#f4f5f7",
    "--input-background": "#181b22",
    "--input-text": "#f4f5f7",
    "--input-placeholder": "#9aa0ab",
    "--sidebar-background": "#16181d",
    "--dialog-background": "#22252d",
    "--card-background": "#22252d",
    "--button-background": "#181b22",
    "--button-text": "#d1d5dc",
    "--surface-hover": "rgba(255, 255, 255, 0.08)",
    "--accent-soft": "rgba(229, 57, 53, 0.13)",
    "--accent-glow": "rgba(229, 57, 53, 0.22)",
    "--accent-active": "#2b1515"
  }
}
```

`id` must contain only letters, numbers, hyphens, and underscores. `name` is
displayed in Settings. `tokens` may contain only the keys shown above. Values
must be hexadecimal colors or `rgb()`/`rgba()` values. Ruby Client always keeps
the primary accent at `#E53935`; accent token overrides are not accepted.

## Icon theme format

An icon theme folder must contain `icon-theme.json`:

```json
{
  "format": "ruby-client-icon-theme",
  "version": 1,
  "id": "example-icons",
  "name": "Example Icons",
  "icons": {
    "arrow": ["m9 18 6-6-6-6"],
    "plus": ["M12 5v14", "M5 12h14"],
    "cube": ["m12 2 9 5-9 5-9-5 9-5Z"],
    "clock": ["M12 7v5l3 2", "M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z"],
    "settings": ["M12 15.5a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7Z"]
  }
}
```

Every supported icon is required. Each icon is an array of SVG path `d`
strings. Ruby Client validates path syntax and rejects scripts, embedded HTML,
external references, and unsupported elements. Missing or invalid icons cause
installation to fail. At runtime, missing icon mappings fall back to the built-in
Ruby Client icon theme.

# VoltCAD versioning

VoltCAD follows semantic versioning (`MAJOR.MINOR.PATCH`). The version lives in one place: `version` in the workspace `Cargo.toml`. Window titles, the About text and the app bundle read it from there (`env!("CARGO_PKG_VERSION")`).

| Change | Bump | Example |
|--------|------|---------|
| New features, or new symbols shipped in the built-in pack or in a new official pack, with old files still opening unchanged | **minor** | 1.3.0 → 1.4.0 |
| A fix to a symbol drawing, a simulation fix or a UI fix, or an iterative `1.7.x` update with compatible files | **patch** | 1.7.0 → 1.7.1 |
| A change that breaks project files from older versions, so they can't be migrated automatically | **major** | 1.x → 2.0.0 |

## Project files

- `.voltcad` files carry `format_version`. A new format version comes with a migration in `Project::migrate`, so older files keep opening. That is a minor release.
- Dropping a migration, or changing a saved field so old files no longer open, is a major release.
- Built-in symbols are saved as `lib:<id>` and pack symbols as `<pack>:<id>`. Never rename an id in a released pack. Add a new id and keep the old one, or the change is major.

## Library packs

- A pack has its own `version` and `min_app`. Raise the pack's minor version for new symbols and its patch version for drawing fixes.
- Set `min_app` to the first VoltCAD version that understands every primitive and model the pack uses. Older apps refuse the pack with a clear message.
- Installing a higher version of an installed pack replaces it. Installing a lower version asks first.

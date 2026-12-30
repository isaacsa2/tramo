# Translating Tramo

| File | What it is |
|---|---|
| `locales/tramo.pot` | every text of the program, in English (made from the code, not edited by hand) |
| `locales/pt_BR.po` | Brazilian Portuguese, a standard language: always complete |
| `locales/ru.po` | Russian, a standard language: always complete |
| `locales/<language>.po` | any language someone adds: a text that is missing is shown in English |

English is the third standard language: it is the text in the code. The files are gettext's `.po`
files, so any translation program reads them: Poedit on a computer; Weblate, Crowdin or another
website for a group.

## With Poedit

1. Open `locales/pt_BR.po` (or your language's file). The texts to do are at the top: the ones without
   a translation, and the ones marked *needs work*, whose English changed.
2. Translate, save.
3. See it in the program without building it: start Tramo with the folder of your files,
   `TRAMO_LOCALES=/path/to/locales tramo` (Windows: `set TRAMO_LOCALES=C:\path\to\locales`, then `tramo.exe`).
   A file is read when its language is first shown, so start the program again after a change.
4. `python3 tools/i18n/i18n.py update` puts the file in the project's order, and `check` finds mistakes.

Keep `{}`, `{n}` and `%d` (the program puts a number or a name there), keys, file names, units and product
names. Follow openOMSI's words for what both programs have: tile, spline, junction, timetable.

## A new text in the code

```rust
tr("Save")                    // the text itself
trc("a bus stop", "Stop")     // the same English with another meaning: say which
```

The context (`"a bus stop"`) is only for the translators, who see it beside the text. Use it when one
English word needs two translations: *Copy* the button and *Copy* the noun, *Light* of a crossing and
*Light* of a model. Then run

```bash
python3 tools/i18n/i18n.py update    # adds the new texts to every file, takes the old ones out
python3 tools/i18n/i18n.py stats     # how far each language is
python3 tools/i18n/i18n.py check     # what CI runs
```

and translate the new texts in `pt_BR.po` and `ru.po`. A reworded text keeps its old translation, marked
*needs work*: it is shown in English until someone has looked at it.

## A new language

```bash
python3 tools/i18n/i18n.py add de    # makes locales/de.po with every text, none translated
```

Translate the file with any of the programs above. The language is in the menus as soon as its file is
in `locales/` (or in the `TRAMO_LOCALES` folder): no code is touched. `add` with a name it does not know
lists the ones it does, openOMSI's languages; another one needs a row in `src/i18n.rs` (`Lang` and
`LANGUAGES`, with their number in `table`), and, for a script the interface's font lacks, a font of the
system's in `src/sysfont.rs`.

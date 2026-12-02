# Interface fonts

- `Inter-Regular.ttf`: [Inter](https://github.com/rsms/inter) 4.1
  (`extras/ttf/Inter-Regular.ttf` from `Inter-4.1.zip`), SIL OFL 1.1
  (`Inter-LICENSE.txt`). Its private-use glyphs (U+E000–U+F8FF) are removed,
  because the icons below live there:

  ```
  pyftsubset Inter-Regular.ttf --unicodes="U+0000-DFFF,U+F900-FFFF,U+10000-10FFFF" \
    --layout-features='*' --glyph-names --notdef-outline \
    --name-IDs='*' --name-languages='*' --output-file=Inter-Regular.ttf
  ```

- `Phosphor.ttf`: [Phosphor Icons](https://phosphoricons.com), regular weight,
  taken from the `egui-phosphor` 0.14.0 crate (`res/Phosphor.ttf`), MIT
  (`Phosphor-LICENSE.txt`). The codepoints used are in `src/icons.rs`.

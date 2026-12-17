# Brand assets

The Vixist logo is a "stacked V": a V built from seven package blocks.

| File | Use |
|---|---|
| `icon.svg` | App icon (1024×1024, rounded square). Source for all platform icons. |
| `mark.svg` | Logo mark without background, for README, website and docs. |

## Colors

| Name | Hex | Use |
|---|---|---|
| Vixist orange | `#E2572B` | Icon background, primary brand color |
| Peach | `#FFE3D3` | Alternate blocks on the icon |
| Light orange | `#F4A07C` | Alternate blocks on the mark |
| White | `#FFFFFF` | Blocks on the icon |

## Generating platform icons

Once the Tauri app exists (`crates/app`), generate `.icns`, `.ico` and PNG sizes from the SVG:

```bash
cd crates/app && npx tauri icon ../../assets/brand/icon.svg
```

# Third-party material

This project's own code is under the license in `LICENSE`. The following are not, and keep their own terms.

## Official keyboard and screen firmware

- `firmware/official/`: the official ND104 screen firmware (V1.2.2) and its graphics file.
- `keyboard-firmware/official/`: the official ND104 keyboard firmware (V3.0.14).

Both are redistributed with the manufacturer's permission, so the app can build custom firmware and restore the
originals without a separate download. They remain the manufacturer's property and are **not** covered by this
project's license. `keyboard-firmware/mods/` holds the screen-link build made from the official keyboard file
(the original with this project's small additions, see `SHA256SUMS`).

ND104 is the keyboard's model name. This is an independent community project, not an official product, and it is not
affiliated with or endorsed by the keyboard's manufacturer.

## Fonts

The clock faces draw their digits with these fonts, rendered into pictures in `firmware/assets.h`. Each is
under the SIL Open Font License 1.1 (or Apache 2.0 where its licence file says so); the licence files are in
`firmware/fonts/`:
Abril Fatface, Archivo Black, Bagel Fat One, Bangers, Bebas Neue, Bowlby One, Bungee, Cinzel Decorative,
Fantasque Sans Mono, Fira Sans, Kanit, Lilita One, Lobster, Luckiest Guy, Michroma, Mochiy Pop One, Monoton,
Noto Serif, Permanent Marker, Rajdhani, Righteous, Shrikhand, Sniglet, Titan One, Yellowtail.

## Data and services

- Town names on the radar screen: GeoNames (`cities15000`), CC BY 4.0, https://www.geonames.org.
- At run time the engine fetches weather from Open-Meteo, rain radar from RainViewer and map tiles from Esri /
  NASA; their terms apply to that data. None of it is stored in this repository.

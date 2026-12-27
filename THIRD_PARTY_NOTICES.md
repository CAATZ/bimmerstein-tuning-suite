# BimmerStein Tuning Suite · Source and third-party notices

## License for the Rust edition

Copyright © 2026 CAATZ and contributors.

This program is free software. You can redistribute it and modify it under the GNU General Public License as published by the Free Software Foundation, either version 3 of the License or, at your option, any later version (`GPL-3.0-or-later`). It is distributed without any warranty, including the implied warranties of merchantability or fitness for a particular purpose. See [LICENSE](LICENSE) for the full terms.

The December 2026 Rust edition adapts the [Python BimmerStein Tuning Suite](https://github.com/CAATZ/bimmerstein-tuning-suite/tree/main), originally released under GPL version 2 or later, with a Rust engine, a Tauri desktop host and a Svelte interface. The terms above apply to the combined edition. Individual components retain their original notices and licenses. The source release includes the application code, lockfiles, tests and [build instructions](docs/BUILD.md).

## Adapted code and project assets

- **RomRaider.** Copyright (C) 2006–2022 RomRaider.com. The calculations in `engine/src/dyno.rs` adapt humid-air density, vehicle power, drag and rolling resistance from `DynoControlPanel.java` at [revision dafe0c3](https://github.com/RomRaider/RomRaider/tree/dafe0c36c1a68efadbeedb2825f3855463fdbc35), via the Python edition's `ecueditor/core/dyno/physics.py`. These parts retain their original [GPL version 2](docs/notices/GPL-2.0.txt) or later terms. RomRaider does not sponsor or endorse this project.
- **MS41 Flasher.** Copyright (c) 2026 CAATZ. Adapted MS41 checksum, CRC and K-line echo logic through the Python edition. [MIT notice](docs/notices/MIT-CAATZ.txt).
- **ECU Map Studio.** Copyright (c) 2026 CAATZ. Adapted numerical methods and review workflows through the Python edition. The same [MIT notice](docs/notices/MIT-CAATZ.txt) applies separately to this material.
- **Application icon and palette.** The Windows icon uses the BimmerStein mark. The classic heatmap follows the Python edition.
- **JetBrains Mono.** Copyright 2020 The JetBrains Mono Project Authors. Regular and Bold use the [SIL Open Font License 1.1](desktop/public/fonts/OFL.txt).
- **Lucide and Feather.** The SVG icons include an adaptation of Lucide's Undo icon. See the [included icon notice](desktop/public/icons/LICENSE-lucide.txt) and the upstream notices below.

## Desktop dependencies

The portable distribution includes Rust dependency notices in `notices/Rust/` and frontend notices in `notices/Frontend/`. The package inventory may include build dependencies. Versions are pinned in the Cargo and pnpm lockfiles.

The desktop uses a WebView2 loader and Rust bindings. See the [Microsoft SDK license](docs/notices/WebView2-SDK-LICENSE.txt), [SDK notices](docs/notices/WebView2-SDK-NOTICE.txt) and [webview2-rs MIT license](docs/notices/webview2-rs-MIT.txt). Windows 10 and 11 use the system WebView2 Runtime. Both Windows 7 installers include a separate copy of Microsoft Edge WebView2 Runtime 109 in `WebView2`. Its Microsoft license and privacy notice are in `docs/notices/WebView2-Runtime-LICENSE.txt` (source file `packaging/WebView2-109.txt`).

| Frontend component | License and credits |
| --- | --- |
| Svelte 5.60.2 | MIT · Copyright (c) 2016–2026 Svelte Contributors. The shared promise helper credits is-promise. |
| clsx 2.1.1 | MIT · Copyright (c) Luke Edwards. |
| Three.js 0.185.1 | MIT · Copyright © 2010–2026 three.js authors. Matrix inversion credits gl-matrix. The closest-point-on-triangle method credits Christer Ericson, *Real-Time Collision Detection*, §5.1.5, Morgan Kaufmann Publishers, © 2005 Elsevier Inc. |
| @tauri-apps/api 2.13.0 | MIT or Apache-2.0 · Copyright (c) 2017–Present Tauri Apps Contributors. Copyright 2019–2024 Tauri Programme within The Commons Conservancy. |

## Additional upstream notices

The [Microsoft tslib notice](docs/notices/Microsoft-tslib.txt) accompanies the Tauri JavaScript helpers. Three.js also credits David Eberly, Geometric Tools, copyright 1998–2018, for ray calculations under the [Boost Software License](docs/notices/Boost-1.0.txt). The dependency sources include material from [Mapbox Earcut](docs/notices/Mapbox-earcut-3.0.2-ISC.txt), [Paper.js](docs/notices/PaperJS-MIT.txt) and [lightgl.js](docs/notices/lightgl-MIT.txt).

### [is-promise](https://github.com/then/is-promise/blob/master/LICENSE)

```text
Copyright (c) 2014 Forbes Lindesay

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### [gl-matrix](https://github.com/toji/gl-matrix/blob/master/LICENSE.md)

```text
Copyright (c) 2015-2025, Brandon Jones, Colin MacKenzie IV.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

### [Lucide and Feather](https://github.com/lucide-icons/lucide/blob/main/LICENSE)

```text
ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

---

The following Lucide icons are derived from the Feather project:

airplay, alert-circle, alert-octagon, alert-triangle, aperture, arrow-down-circle, arrow-down-left, arrow-down-right, arrow-down, arrow-left-circle, arrow-left, arrow-right-circle, arrow-right, arrow-up-circle, arrow-up-left, arrow-up-right, arrow-up, at-sign, calendar, cast, check, chevron-down, chevron-left, chevron-right, chevron-up, chevrons-down, chevrons-left, chevrons-right, chevrons-up, circle, clipboard, clock, code, columns, command, compass, corner-down-left, corner-down-right, corner-left-down, corner-left-up, corner-right-down, corner-right-up, corner-up-left, corner-up-right, crosshair, database, divide-circle, divide-square, dollar-sign, download, external-link, feather, frown, hash, headphones, help-circle, info, italic, key, layout, life-buoy, link-2, link, loader, lock, log-in, log-out, maximize, meh, minimize, minimize-2, minus-circle, minus-square, minus, monitor, moon, more-horizontal, more-vertical, move, music, navigation-2, navigation, octagon, pause-circle, percent, plus-circle, plus-square, plus, power, radio, rss, search, server, share, shopping-bag, sidebar, smartphone, smile, square, table-2, tablet, target, terminal, trash-2, trash, triangle, tv, type, upload, x-circle, x-octagon, x-square, x, zoom-in, zoom-out

The MIT License (MIT) (for the icons listed above)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

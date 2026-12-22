# Third-party work

Squig Effects contains code and data that was ported or copied from the projects below. Their notices follow.

## PublicGraphTool

The curve, filter, loudness, colour and AutoEQ maths in `crates/squig-core` are ported from
[PublicGraphTool](https://github.com/HarutoHiroki/PublicGraphTool) by Haruto Hiroki, with contributions by Rohsa, MRS,
potatosalad775 and [others](https://github.com/HarutoHiroki/PublicGraphTool/graphs/contributors).

```
MIT License

Copyright (c) 2024 Haruto Hiroki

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

## CrinGraph

PublicGraphTool builds on [CrinGraph](https://github.com/mlochbaum/CrinGraph) by Marshall Lochbaum.

```
Copyright (c) 2019 Marshall Lochbaum

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY
AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT,
INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM
LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR
OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
PERFORMANCE OF THIS SOFTWARE.
```

## AutoEq

The website's filter formulas come from [AutoEq](https://github.com/jaakkopasanen/AutoEq) by Jaakko Pasanen, under the MIT
License (Copyright (c) 2018-2022 Jaakko Pasanen, the same terms as above).

## EasyEffects

The window layout, several interface components and the table of effect settings follow
[EasyEffects](https://github.com/wwmm/easyeffects) by Wellington Wallace and contributors, under the GNU General Public
License, version 3 or later. The full text is in `LICENSE`.

## Breeze

`crates/squig-app/resources/Dark.colors` is the Breeze Dark colour scheme by KDE, under the GNU Lesser General Public License,
version 2 or later. Its authors are named in the file.

## Libraries

Rust libraries are listed in `Cargo.lock`. `cargo deny check licenses` confirms that all of them can be combined with
GPL-3.0-or-later. Qt, Kirigami and Kirigami Addons are used under the LGPL from the packages of your distribution.

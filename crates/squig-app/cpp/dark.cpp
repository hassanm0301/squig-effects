// SPDX-License-Identifier: GPL-3.0-or-later
// Makes the window dark whatever the desktop uses. Kirigami reads its colours from the scheme file,
// controls from the palette, and a few styles from the colour scheme hint, so all three are needed.
#include <QApplication>
#include <QPalette>
#include <QStyleHints>

extern "C" void squig_force_dark()
{
    qApp->setProperty("KDE_COLOR_SCHEME_PATH", QStringLiteral(":/theme/Dark.colors"));

    const QColor window(0x20, 0x23, 0x26);
    const QColor view(0x14, 0x16, 0x18);
    const QColor button(0x29, 0x2c, 0x30);
    const QColor text(0xfc, 0xfc, 0xfc);
    const QColor muted(0xa1, 0xa9, 0xb1);
    const QColor highlight(0x3d, 0xae, 0xe9);

    QPalette palette;
    palette.setColor(QPalette::Window, window);
    palette.setColor(QPalette::WindowText, text);
    palette.setColor(QPalette::Base, view);
    palette.setColor(QPalette::AlternateBase, window);
    palette.setColor(QPalette::Text, text);
    palette.setColor(QPalette::PlaceholderText, muted);
    palette.setColor(QPalette::Button, button);
    palette.setColor(QPalette::ButtonText, text);
    palette.setColor(QPalette::Highlight, highlight);
    palette.setColor(QPalette::HighlightedText, text);
    palette.setColor(QPalette::ToolTipBase, button);
    palette.setColor(QPalette::ToolTipText, text);
    palette.setColor(QPalette::Link, highlight);
    for (const auto role : {QPalette::WindowText, QPalette::Text, QPalette::ButtonText}) {
        palette.setColor(QPalette::Disabled, role, muted.darker(150));
    }
    QApplication::setPalette(palette);
    QGuiApplication::styleHints()->setColorScheme(Qt::ColorScheme::Dark);
}

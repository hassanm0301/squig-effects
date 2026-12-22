// SPDX-License-Identifier: GPL-3.0-or-later
// Sets the icon of the window, and says what is missing if the window cannot be made. Without this, the app would run on unseen.
#include <QApplication>
#include <QIcon>
#include <QMessageBox>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QTextStream>
#include <QUrl>

extern "C" void squig_set_icon()
{
    QApplication::setWindowIcon(QIcon(QStringLiteral(":/icon.svg")));
}

/// Returns whether there is a window. If not, it shows why.
extern "C" bool squig_has_started(QQmlApplicationEngine *engine, const char *page)
{
    if (!engine->rootObjects().isEmpty()) {
        return true;
    }
    // Loading the page again gives the reasons.
    const QQmlComponent component(engine, QUrl(QString::fromUtf8(page)));
    const QString reasons = component.errorString();
    const QString text = QCoreApplication::translate("Startup",
        "Squig Effects cannot show its window. A part that it needs is missing or too old. Install Kirigami, "
        "Kirigami Add-ons and the KDE desktop style for Qt Quick (qqc2-desktop-style).");
    QTextStream(stderr) << text << "\n\n" << reasons << Qt::endl;

    QMessageBox box(QMessageBox::Critical, QStringLiteral("Squig Effects"), text);
    box.setInformativeText(reasons.section(QLatin1Char('\n'), 0, 4));
    box.exec();
    return false;
}

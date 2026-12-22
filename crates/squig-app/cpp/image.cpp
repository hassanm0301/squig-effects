// SPDX-License-Identifier: GPL-3.0-or-later
// Turns an SVG picture into a PNG file, with twice as many pixels as its size says.
#include <QBuffer>
#include <QFile>
#include <QImageReader>
#include <QImageWriter>

/// Returns 0, 1 if the picture cannot be read, or 2 if the file cannot be written.
extern "C" int squig_write_png(const char *svg, size_t length, const char *path)
{
    QByteArray data = QByteArray::fromRawData(svg, static_cast<qsizetype>(length));
    QBuffer buffer(&data);
    QImageReader reader(&buffer, "svg");
    reader.setScaledSize(reader.size() * 2);
    const QImage image = reader.read();
    if (image.isNull()) {
        return 1;
    }
    QImageWriter writer(QFile::decodeName(path), "png");
    return writer.write(image) ? 0 : 2;
}

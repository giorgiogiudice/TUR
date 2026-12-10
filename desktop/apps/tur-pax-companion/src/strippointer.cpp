// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#include "strippointer.h"

#include <QCoreApplication>
#include <QMouseEvent>
#include <QTextStream>
#include <QVariant>

StripPointer::StripPointer(QObject *strip, bool trace, QObject *parent)
    : QObject(parent)
    , m_strip(strip)
    , m_trace(trace)
{
}

double StripPointer::height() const
{
    return m_strip->property("height").toDouble();
}

double StripPointer::shift() const
{
    return m_placedHeight < 0 ? 0 : height() - m_placedHeight;
}

bool StripPointer::eventFilter(QObject *watched, QEvent *event)
{
    if (watched != m_strip || m_resending)
        return QObject::eventFilter(watched, event);
    const QEvent::Type type = event->type();
    if (type == QEvent::Enter || type == QEvent::MouseMove) {
        // The compositor said where the pointer is on the strip as it is.
        m_placedHeight = height();
        if (m_trace) {
            QTextStream out(stderr);
            out << "tur-pax-companion: trace: pointer ";
            if (type == QEvent::MouseMove) {
                const auto *mouse = static_cast<QMouseEvent *>(event);
                out << "at " << mouse->position().x() << ',' << mouse->position().y();
            } else {
                out << "entered";
            }
            out << " in a strip " << m_strip->property("width").toDouble() << " x " << height() << '\n';
        }
        return QObject::eventFilter(watched, event);
    }
    if (type != QEvent::MouseButtonPress && type != QEvent::MouseButtonRelease
        && type != QEvent::MouseButtonDblClick)
        return QObject::eventFilter(watched, event);

    const auto *mouse = static_cast<QMouseEvent *>(event);
    const double by = shift();
    if (m_trace) {
        QTextStream out(stderr);
        out << "tur-pax-companion: trace: "
            << (type == QEvent::MouseButtonPress     ? "press"
                : type == QEvent::MouseButtonRelease ? "release"
                                                     : "double click")
            << " at " << mouse->position().x() << ',' << mouse->position().y() << " in a strip "
            << m_strip->property("width").toDouble() << " x " << height();
        if (by != 0)
            out << ", where the pointer was on a strip " << m_placedHeight << " high: given at "
                << mouse->position().x() << ',' << mouse->position().y() + by;
        out << '\n';
    }
    if (by == 0)
        return QObject::eventFilter(watched, event);

    const QPointF down(0, by);
    QMouseEvent moved(type, mouse->position() + down, mouse->scenePosition() + down, mouse->globalPosition() + down,
                      mouse->button(), mouse->buttons(), mouse->modifiers(), mouse->pointingDevice());
    moved.setTimestamp(mouse->timestamp());
    m_resending = true;
    QCoreApplication::sendEvent(m_strip, &moved);
    m_resending = false;
    event->setAccepted(moved.isAccepted());
    return true;
}

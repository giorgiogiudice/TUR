// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0
#pragma once

#include <QObject>

// Where a press on the strip really is (docs/architecture/
// tur-pax-companion.md, section 2).
//
// The strip is anchored to the screen's bottom edge and grows and shrinks
// upwards as the bubble, the notice or the menu opens and closes: everything
// on it, the character included, moves down in the strip's own coordinates
// by as much as the strip grew. A Wayland client is told where the pointer
// is on its surface only when the pointer enters it or moves, and KWin says
// nothing when a surface grows under a pointer that stays still: the next
// press is given where the pointer was on the strip as it was. Run
// 48664602631: the press that should have opened the ask bar was given at
// 1252,24 in a strip 249 high, inside the bubble, where the character had
// been while the strip was 56 high; the character was at 1252,217, where
// the same point of the screen was given on the next move.
//
// Installed as an event filter on the strip: a press, a release or a double
// click given while the strip's height differs from its height when the
// pointer was last placed on it is moved down by the difference, and given
// in its place.
class StripPointer : public QObject
{
    Q_OBJECT

public:
    // `strip` has a property "height" (a QWindow's). With `trace`, every
    // pointer event the strip is given is written to the standard error.
    explicit StripPointer(QObject *strip, bool trace = false, QObject *parent = nullptr);

    // How far down a press given now is moved: 0 while the pointer was last
    // placed on the strip as it is, or has not been placed on it.
    double shift() const;

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    double height() const;

    QObject *m_strip;
    // The strip's height when the pointer was last placed on it; less than
    // 0: never.
    double m_placedHeight = -1;
    bool m_trace;
    bool m_resending = false;
};

"""Generate the pointer track for a 960 × 540 glasshouse recording on Rune's virtual clock."""
import json
import sys
from math import sin, pi

events = []


def event(t, kind, x, y):
    events.append(dict(t=round(t, 5), type=kind, x=round(x, 2), y=round(y, 2)))


def move(start, end, x, y, arc=0):
    x0, y0 = events[-1]["x"], events[-1]["y"]
    frames = round((end - start) * 60)
    for i in range(1, frames + 1):
        p = i / frames
        k = p * p * (3 - 2 * p)
        event(start + p * (end - start), "move",
              x0 + (x - x0) * k, y0 + (y - y0) * k + arc * sin(pi * k))


def click(t):
    x, y = events[-1]["x"], events[-1]["y"]
    event(t, "down", x, y)
    event(t + 0.08, "up", x, y)


def utility():
    # Allow Copied to return to the hex before the next click.
    event(0, "move", 872, 178)
    move(0.06, 0.49, 717, 251, -15)
    click(0.57)
    move(0.69, 1.07, 787, 207, -12)

    # Recopy the blue hex using the copy icon.
    move(2.34, 2.91, 405, 425, 49)
    click(3.08)
    move(3.33, 3.77, 530, 380, 6)

    # Catch coral, then recall lime from history to close the loop.
    move(4.32, 4.92, 632, 181, -25)
    click(5.06)
    move(5.2, 5.57, 699, 112, -5)
    move(6.78, 7.40, 302, 425, 50)
    click(7.58)
    move(7.88, 8.97, 872, 178, 103)


def card():
    event(0, "move", 717, 251)
    click(0.57)
    # Park the pointer below the social crop while the tongue is extended.
    event(0.7, "move", 959.9, 539.9)


def gestures():
    # Four six-second takes. Two seconds between takes allow the next
    # swatch to settle. Park the pointer outside the crop between gestures.
    # Trace the back, following its curve.
    event(0, "move", 383, 96)
    move(0.15, 0.61, 378, 248)
    move(0.7, 2.11, 209, 250, -34)
    move(2.24, 2.75, 235, 96)
    move(4.5, 5.5, 383, 96)

    # Coral. Pick him up by the shoulder and release over the ledge.
    move(6.1, 6.56, 201, 425)
    click(6.62)
    move(6.77, 7.64, 320, 95)
    move(8.86, 9.44, 304, 274)
    event(9.54, "down", 304, 274)
    move(9.58, 10.1, 318, 228, -5)
    move(10.13, 10.98, 287, 227, 3)
    move(11.02, 11.45, 305, 241)
    event(11.49, "up", 305, 241)
    move(11.68, 12.22, 320, 95)

    # Blue. Reverse direction inside the tail.
    move(14.1, 14.56, 235, 425)
    click(14.61)
    move(14.81, 15.58, 155, 445)
    move(18.64, 19.1, 171, 338)
    for i in range(5):
        move(19.1 + i * 0.16, 19.26 + i * 0.16, 138 if i % 2 == 0 else 171, 338)
    move(20.03, 20.48, 155, 445)

    # Gold. Give him four full seconds of sleep before waking him.
    move(22.11, 22.56, 269, 425)
    click(22.61)
    move(22.81, 23.67, 161, 98)
    move(24.03, 24.36, 161, 243)
    click(24.40)
    move(24.61, 25.1, 161, 98)
    move(28.1, 28.57, 161, 243)
    click(28.64)
    move(28.82, 29.27, 161, 98)


if __name__ == "__main__":
    if "--card" in sys.argv:
        card()
    elif "--gestures" in sys.argv:
        gestures()
    else:
        utility()
    print(json.dumps(dict(events=events)))

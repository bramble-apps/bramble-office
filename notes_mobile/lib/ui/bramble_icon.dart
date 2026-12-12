// The suite's icon font, Bramble Icons, as the desktop draws it (kn-ui icons.rs; Letters'
// desktop/icons.dart drawGlyph): one font size for every icon (a whole number of device
// pixels), centred on the glyph's own ink, nudged where its weight sits off centre, and put on
// the pixel grid so it stays sharp. The desktop Notes takes its toolbar's Sidebar, Table,
// Paperclip (Media), Share, Search and Lock from it (nt-app icons.rs `suite`).
import 'dart:math' as math;

import 'package:flutter/widgets.dart';

import 'bramble_glyphs.dart';

/// The suite glyphs Notes uses, as IconData so the bars and menus can hold them like any symbol
/// (glyphIcon and the touch menus draw them with [BrambleIcon]; nt-app icons.rs `suite`).
const brambleSidebar = IconData(0xF04B7, fontFamily: brambleFamily);
const brambleTable = IconData(0xF052E, fontFamily: brambleFamily);
const brambleMedia = IconData(0xF03F5, fontFamily: brambleFamily);
const brambleShare = IconData(0xF0220, fontFamily: brambleFamily);
const brambleSearch = IconData(0xF036A, fontFamily: brambleFamily);
const brambleLock = IconData(0xF0361, fontFamily: brambleFamily);
const brambleUnlock = IconData(0xF0360, fontFamily: brambleFamily);

/// The glyph's name for one of the IconData above (null for any other icon).
String? brambleName(IconData icon) {
  if (icon.fontFamily != brambleFamily) return null;
  for (final e in brambleGlyphs.entries) {
    if (e.value.$1 == icon.codePoint) return e.key;
  }
  return null;
}

/// The size that gives a suite glyph the bars' one optical size: its ink's largest side 0.86 of
/// `size`, as glass.dart's opticalSize scales the Cupertino glyphs beside it (the checklist
/// circle's).
double brambleOptical(String name, double size) {
  final g = brambleGlyphs[name];
  if (g == null) return size;
  final ink = math.max(g.$4 - g.$2, g.$5 - g.$3);
  return size * 0.86 / ink;
}

/// `icon` at `size`: a suite glyph drawn as the desktop draws it (at the optical size), any
/// other icon as an Icon.
Widget suiteOrIcon(IconData icon, double size, Color color) {
  final name = brambleName(icon);
  return name == null ? Icon(icon, size: size, color: color) : BrambleIcon(name, size: brambleOptical(name, size), color: color);
}

/// The icon named `name` (kn_ui::icons::Icon's name: 'Search', 'Lock'…) in a square of `size`;
/// its colour is the IconTheme's unless given.
class BrambleIcon extends StatelessWidget {
  const BrambleIcon(this.name, {super.key, this.size = 24, this.color, this.semanticLabel});
  final String name;
  final double size;
  final Color? color;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) {
    final color = this.color ?? IconTheme.of(context).color ?? const Color(0xFF000000);
    final ppp = MediaQuery.maybeDevicePixelRatioOf(context) ?? 1.0;
    // (its own size, centred, in whatever box holds it, as an Icon keeps its size: a tight box,
    // like a glass button's 48 dp, would otherwise stretch it)
    final icon = Align(
      widthFactor: 1,
      heightFactor: 1,
      child: CustomPaint(size: Size.square(size), painter: _GlyphPainter(name, color, ppp)),
    );
    return semanticLabel == null ? ExcludeSemantics(child: icon) : Semantics(label: semanticLabel, child: icon);
  }
}

final _cache = <(int, double, int), TextPainter>{};

/// Draws the glyph in `r`; false when the font has none for `name`.
bool drawBrambleGlyph(Canvas c, Rect r, String name, Color color, double ppp) {
  final g = brambleGlyphs[name];
  if (g == null) return false;
  final (cp, l, t, rt, b, ox, oy) = g;
  final size = math.max(1.0, (r.width * ppp).round() / ppp);
  final key = (cp, size, color.toARGB32());
  var tp = _cache[key];
  if (tp == null) {
    if (_cache.length > 200) _cache.clear();
    tp = TextPainter(
      text: TextSpan(
        text: String.fromCharCode(cp),
        style: TextStyle(fontFamily: brambleFamily, fontSize: size, height: 1, color: color, leadingDistribution: TextLeadingDistribution.even),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    _cache[key] = tp;
  }
  // the ink's centre from the painter's origin: its box from the baseline (the font's ascent
  // below the line's top)
  final base = tp.computeDistanceToActualBaseline(TextBaseline.alphabetic);
  final ink = Offset((l + rt) / 2 * size, base + ((t + b) / 2 - brambleAscent) * size);
  var at = r.center - ink + Offset(ox, oy) * size / 24;
  at = Offset((at.dx * ppp).round() / ppp, (at.dy * ppp).round() / ppp);
  tp.paint(c, at);
  return true;
}

class _GlyphPainter extends CustomPainter {
  _GlyphPainter(this.name, this.color, this.ppp);
  final String name;
  final Color color;
  final double ppp;

  @override
  void paint(Canvas canvas, Size size) => drawBrambleGlyph(canvas, Offset.zero & size, name, color, ppp);

  @override
  bool shouldRepaint(_GlyphPainter o) => o.name != name || o.color != color || o.ppp != ppp;
}

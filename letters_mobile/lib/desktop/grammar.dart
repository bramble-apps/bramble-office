// Grammar (Harper), spelling and Readability, drawn here from the engine's data (ffi.rs
// lt_grammar, grammarapi.rs): the card of a tapped mark on the page (grammar_ui.rs popover),
// Format > Review's Problems pane with its Grammar and Readability sides (spelling.rs pane) and
// Settings > Grammar (grammar_ui.rs settings_tab). Touch sizes as the rest of the app (40-point
// buttons, rows a finger can hit); there is no hover, so an ⓘ shows its text on a tap.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../engine.dart';
import 'inspector.dart';
import 'look.dart';
import 'widgets.dart';
import 'windows.dart' show DTextField;

Color _c(dynamic v) => Color((v as int?) ?? 0xFF1AA9D6);

/// A kind's dot (grammar_ui::dot).
class KindDot extends StatelessWidget {
  const KindDot(this.color, {super.key});
  final Color color;
  @override
  Widget build(BuildContext context) => Container(
    width: 8,
    height: 8,
    margin: const EdgeInsets.symmetric(horizontal: 1),
    decoration: BoxDecoration(color: color, shape: BoxShape.circle),
  );
}

/// A suggestion: a tinted pill in the issue's colour (grammar_ui::suggestion_button).
class _Pill extends StatefulWidget {
  const _Pill(this.label, this.color, this.onTap);
  final String label;
  final Color color;
  final VoidCallback onTap;
  @override
  State<_Pill> createState() => _PillState();
}

class _PillState extends State<_Pill> {
  bool _down = false;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final c = widget.color;
    final text = look.light ? Color.lerp(c, Colors.black, 0.15)! : Color.lerp(c, Colors.white, 0.2)!;
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTapDown: (_) => setState(() => _down = true),
      onTapCancel: () => setState(() => _down = false),
      onTapUp: (_) {
        setState(() => _down = false);
        widget.onTap();
      },
      child: Container(
        constraints: const BoxConstraints(minHeight: 36, minWidth: 44),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
        decoration: BoxDecoration(
          color: c.withValues(alpha: _down ? 0.34 : 0.14),
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: c.withValues(alpha: _down ? 0.8 : 0.45)),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.center,
          children: [Text(widget.label, style: Look.font(14.5, text, bold: true).copyWith(height: 1.2))],
        ),
      ),
    );
  }
}

/// A plain button with an outline (grammar_ui::outline_button).
class _Outline extends StatelessWidget {
  const _Outline(this.label, this.onTap);
  final String label;
  final VoidCallback onTap;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: Container(
        height: 36,
        padding: const EdgeInsets.symmetric(horizontal: 16),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: look.gray(0x58)),
        ),
        // (as wide as its label)
        child: Center(widthFactor: 1, child: Text(label, style: Look.font(14.5, look.text))),
      ),
    );
  }
}

/// A link in the accent colour (grammar_ui::link_button), tall enough for a finger.
class _Link extends StatelessWidget {
  const _Link(this.label, this.onTap, {this.size = 14});
  final String label;
  final VoidCallback onTap;
  final double size;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: SizedBox(
        height: 36,
        child: Center(widthFactor: 1, child: Text(label, style: Look.font(size, look.accent))),
      ),
    );
  }
}

/// An ⓘ: tapped, its text shows (the desktop shows it on hover).
class _InfoButton extends StatelessWidget {
  const _InfoButton({required this.open, required this.onTap});
  final bool open;
  final VoidCallback onTap;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: SizedBox(
        width: 36,
        height: 36,
        child: Center(child: Text('ⓘ', style: Look.font(16, open ? look.accent : look.textDim))),
      ),
    );
  }
}

/// The ⓘ's text, in a box under what it explains.
class _InfoText extends StatelessWidget {
  const _InfoText(this.text);
  final String text;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return Container(
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: look.text.withValues(alpha: 0.06),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: look.separator),
      ),
      child: Text(text, style: Look.font(13.5, look.text).copyWith(height: 1.3)),
    );
  }
}

// ------------------------------------------------------------------ the card on the page

/// Which way the card's point goes (set when it's laid out, read when it's painted).
class _TipSide {
  bool below = false;
}

/// The card of a tapped mark (grammar_ui::popover): above the words with a point at them
/// (below them near the top of the view), its title, an ⓘ and a close button, what's wrong,
/// its fixes, then Ignore and the rule's switch. `anchor`: the words' lines (view-local).
class GrammarCard extends StatefulWidget {
  const GrammarCard({super.key, required this.card, required this.lines, required this.bounds, required this.onAct, required this.onClose});
  final Map<String, dynamic> card;
  final List<Rect> lines;

  /// The pages' view (local): the card stays inside it, under the toolbar.
  final Rect bounds;
  final void Function(String action) onAct;
  final VoidCallback onClose;

  @override
  State<GrammarCard> createState() => _GrammarCardState();
}

class _GrammarCardState extends State<GrammarCard> {
  bool _info = false;
  final _tip = _TipSide();

  @override
  void didUpdateWidget(GrammarCard old) {
    super.didUpdateWidget(old);
    if (old.card['ignore'] != widget.card['ignore']) _info = false;
  }

  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final lines = widget.lines;
    if (lines.isEmpty) return const SizedBox.shrink();
    final anchor = lines.skip(1).fold(lines.first, (Rect u, r) => u.expandToInclude(r));
    final b = widget.bounds;
    final w = math.min(320.0, b.width - 16);
    final c = widget.card;
    final col = _c(c['color']);
    final ours = c['ours'] == true;
    final fixes = [for (final f in (c['fixes'] as List? ?? [])) f as Map];
    final links = [for (final l in (c['links'] as List? ?? [])) l as Map];
    // (scrolled out of sight: it fades away, and back as the words return)
    final seen = anchor.bottom > b.top + 6 && anchor.top < b.bottom - 4 && anchor.right > b.left && anchor.left < b.right;
    final border = look.gray(0x48);
    final body = Container(
      width: w,
      // (the buttons' touch room counted in: the visible gaps top and bottom match the sides)
      padding: const EdgeInsets.fromLTRB(16, 10, 16, 8),
      decoration: BoxDecoration(
        color: look.panel,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: border),
        boxShadow: const [BoxShadow(color: Color(0x5A000000), blurRadius: 16, offset: Offset(0, 4))],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          // (the row as tall as its buttons; the title's line in the middle)
          SizedBox(
            height: 36,
            child: Row(
              children: [
                KindDot(col),
                const SizedBox(width: 8),
                Expanded(
                  child: Row(
                    children: [
                      Flexible(
                        child: Text(c['title'] as String? ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(17, look.text, bold: true)),
                      ),
                      _InfoButton(open: _info, onTap: () => setState(() => _info = !_info)),
                    ],
                  ),
                ),
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: widget.onClose,
                  child: SizedBox(
                    width: 40,
                    height: 36,
                    // (flush with the card's right margin, the room for a finger to its left)
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: Container(
                        width: 30,
                        height: 28,
                        decoration: BoxDecoration(
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(color: look.gray(0x58)),
                        ),
                        child: Icon(Icons.close_rounded, size: 17, color: look.textDim),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
          if (_info) ...[const SizedBox(height: 8), _InfoText(c['info'] as String? ?? '')],
          const SizedBox(height: 10),
          Text(c['message'] as String? ?? '', style: Look.font(15, ours ? look.textDim : look.text).copyWith(height: 1.3)),
          if (c['none'] != null) ...[const SizedBox(height: 10), Text(c['none'] as String, style: Look.font(14.5, look.textDim))],
          if (fixes.isNotEmpty) ...[
            const SizedBox(height: 12),
            Wrap(spacing: 8, runSpacing: 8, children: [for (final f in fixes) _Pill(f['label'] as String, col, () => widget.onAct(f['action'] as String))]),
          ],
          const SizedBox(height: 12),
          Wrap(
            spacing: 16,
            runSpacing: 4,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [_Outline('Ignore', () => widget.onAct(c['ignore'] as String)), for (final l in links) _Link(l['label'] as String, () => widget.onAct(l['action'] as String))],
          ),
        ],
      ),
    );
    return IgnorePointer(
      ignoring: !seen,
      child: AnimatedOpacity(
        opacity: seen ? 1 : 0,
        duration: const Duration(milliseconds: 150),
        child: CustomMultiChildLayout(
          delegate: _CardPlace(lines, anchor, b, w, _tip),
          children: [
            LayoutId(id: #card, child: body),
            LayoutId(
              id: #tip,
              child: CustomPaint(painter: _TipPainter(_tip, look.panel)),
            ),
          ],
        ),
      ),
    );
  }
}

class _CardPlace extends MultiChildLayoutDelegate {
  _CardPlace(this.lines, this.anchor, this.bounds, this.w, this.tip);
  final List<Rect> lines;
  final Rect anchor, bounds;
  final double w;
  final _TipSide tip;

  @override
  void performLayout(Size size) {
    final s = layoutChild(#card, BoxConstraints(minWidth: w, maxWidth: w, maxHeight: math.max(120, bounds.height - 20)));
    final h = s.height;
    final top = bounds.top + 6;
    final below = anchor.top - 14 - h < top;
    final x = (anchor.center.dx - w / 2).clamp(bounds.left + 8, math.max(bounds.right - 8 - w, bounds.left + 8)).toDouble();
    final y = below ? anchor.bottom + 12 : anchor.top - 12 - h;
    positionChild(#card, Offset(x, y));
    // the point at the words (at the first or last line's middle)
    final near = below ? lines.last : lines.first;
    final tx = (lines.length > 1 ? anchor.center.dx : near.center.dx).clamp(x + 18, x + w - 18).toDouble();
    layoutChild(#tip, BoxConstraints.tight(const Size(18, 9)));
    positionChild(#tip, below ? Offset(tx - 9, y - 8) : Offset(tx - 9, y + h - 1));
    tip.below = below;
  }

  @override
  bool shouldRelayout(_CardPlace old) => true;
}

class _TipPainter extends CustomPainter {
  _TipPainter(this.tip, this.fill);
  final _TipSide tip;
  final Color fill;
  @override
  void paint(Canvas c, Size s) {
    final p = tip.below
        ? (Path()..addPolygon([Offset(0, s.height), Offset(s.width, s.height), Offset(s.width / 2, 0)], true))
        : (Path()..addPolygon([Offset.zero, Offset(s.width, 0), Offset(s.width / 2, s.height)], true));
    c.drawPath(p, Paint()..color = fill);
  }

  @override
  bool shouldRepaint(_TipPainter o) => true;
}

/// The marks on the pages (canvas.rs draw_marks), drawn over the strips: Readability's tints
/// as if under the text (multiplied into the white page), then each spelling, grammar and style
/// mark's faint tint and dots in its kind's colour. `at` maps page points to the view.
void paintGrammarMarks(Canvas canvas, Map<String, dynamic> gm, Offset Function(int page, double x, double y) at, int pages, double zoom) {
  final marks = [for (final m in (gm['marks'] as List? ?? [])) m as Map];
  final writing = gm['writing'] == true;
  List<double> l(dynamic v) => [for (final n in v as List) (n as num).toDouble()];
  Rect rect(List<double> v) => Rect.fromPoints(at(v[0].toInt(), v[1], v[2]), at(v[0].toInt(), v[3], v[4]));
  // Readability's: sentences, and the words in them in their own colour in place of the
  // sentence's (the desktop paints them over it, under the text)
  final words = Path();
  for (final m in marks) {
    if (m['ours'] != true || m['sentence'] == true) continue;
    for (final r in (m['rects'] as List)) {
      final v = l(r);
      if (v[0].toInt() < pages) words.addRRect(RRect.fromRectAndRadius(rect(v), const Radius.circular(1.5)));
    }
  }
  for (final pass in [true, false]) {
    for (final m in marks) {
      if (m['ours'] != true || (m['sentence'] == true) != pass) continue;
      final paint = Paint()
        ..color = _c(m['fill'])
        ..blendMode = BlendMode.multiply;
      for (final r in (m['rects'] as List)) {
        final v = l(r);
        if (v[0].toInt() >= pages) continue;
        final box = RRect.fromRectAndRadius(rect(v), const Radius.circular(1.5));
        canvas.drawPath(pass ? Path.combine(PathOperation.difference, Path()..addRRect(box), words) : (Path()..addRRect(box)), paint);
      }
    }
  }
  final k = zoom.clamp(0.8, 1.6);
  for (final m in marks) {
    if (m['ours'] == true) continue;
    final col = _c(m['color']);
    for (final r in (m['rects'] as List)) {
      final v = l(r);
      if (v[0].toInt() >= pages) continue;
      final box = rect(v);
      // (on the Readability side, spelling and grammar problems are tinted green: "writing issues")
      if (writing) {
        canvas.drawRRect(
          RRect.fromRectAndRadius(box, const Radius.circular(1.5)),
          Paint()
            ..color = _c(m['fill'])
            ..blendMode = BlendMode.multiply,
        );
      }
      final y = at(v[0].toInt(), 0, v[4] - 1.5).dy;
      canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTRB(box.left, box.top, math.max(box.right, box.left + 3), y + 1), const Radius.circular(2)), Paint()..color = col.withValues(alpha: 0.13));
      final dot = Paint()..color = col;
      for (var x = box.left; x < box.right; x += 3.5 * k) {
        canvas.drawCircle(Offset(x, y), 1.1 * k, dot);
      }
    }
  }
}

/// The mark under `local` (a word's before the sentence's round it), or null. `slop`: a
/// finger's reach round each mark.
int? grammarMarkAt(Map<String, dynamic>? gm, Offset local, Offset Function(int page, double x, double y) at, int pages, {double slop = 4}) {
  if (gm == null) return null;
  final marks = [for (final m in (gm['marks'] as List? ?? [])) m as Map];
  // (right on a mark first, then within the reach: lines sit close at a small zoom)
  for (final reach in [0.0, slop]) {
    for (final sentence in [false, true]) {
      for (final m in marks) {
        if ((m['sentence'] == true) != sentence) continue;
        for (final r in (m['rects'] as List)) {
          final v = [for (final n in r as List) (n as num).toDouble()];
          if (v[0].toInt() >= pages) continue;
          final box = Rect.fromPoints(at(v[0].toInt(), v[1], v[2]), at(v[0].toInt(), v[3], v[4]));
          if (box.inflate(reach).contains(local)) return m['i'] as int;
        }
      }
    }
  }
  return null;
}

// ------------------------------------------------------------------ Format > Review

/// A count in a pill of the kind's colour (spelling.rs count_pill).
class _Count extends StatelessWidget {
  const _Count(this.n, this.color);
  final int n;
  final Color color;
  @override
  Widget build(BuildContext context) => Container(
    constraints: const BoxConstraints(minWidth: 28),
    height: 24,
    padding: const EdgeInsets.symmetric(horizontal: 7),
    decoration: BoxDecoration(color: color, borderRadius: BorderRadius.circular(6)),
    alignment: Alignment.center,
    child: Text('$n', style: Look.font(14, Colors.white, bold: true)),
  );
}

/// An eye: open (shown) or shut (hidden) (spelling.rs eye).
class _Eye extends StatelessWidget {
  const _Eye(this.shown, this.onTap);
  final bool shown;
  final VoidCallback onTap;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: SizedBox(width: 40, height: 32, child: CustomPaint(painter: _EyePainter(shown, look.textDim))),
    );
  }
}

class _EyePainter extends CustomPainter {
  _EyePainter(this.shown, this.col);
  final bool shown;
  final Color col;
  @override
  void paint(Canvas c, Size s) {
    final m = s.center(Offset.zero);
    final p = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1.5
      ..color = col;
    const rx = 8.5, ry = 5.0;
    final path = Path()..moveTo(m.dx - rx, m.dy);
    for (var i = 1; i <= 16; i++) {
      final t = i / 16 * math.pi;
      path.lineTo(m.dx - rx * math.cos(t), m.dy - ry * math.sin(t));
    }
    for (var i = 1; i <= 16; i++) {
      final t = i / 16 * math.pi;
      path.lineTo(m.dx + rx * math.cos(t), m.dy + ry * math.sin(t));
    }
    c.drawPath(path, p);
    c.drawCircle(m, 2.2, Paint()..color = col);
    if (!shown) c.drawLine(m + const Offset(-8, 6), m + const Offset(8, -6), p..strokeWidth = 1.7);
  }

  @override
  bool shouldRepaint(_EyePainter o) => o.shown != shown || o.col != col;
}

/// The Problems pane (spelling.rs pane) in Format's Review tab: Grammar | Readability, then
/// the count and the kinds found with a card per problem, or the reading grade and a card per
/// kind of highlight.
class ProblemsPane extends StatefulWidget {
  const ProblemsPane({super.key, required this.ins, required this.tabs});
  final InspectorState ins;
  final List<String> tabs;
  @override
  State<ProblemsPane> createState() => _ProblemsPaneState();
}

class _ProblemsPaneState extends State<ProblemsPane> {
  Engine get e => widget.ins.engine;
  Map<String, dynamic> _p = {};
  Timer? _poll;
  int _rev = -1;
  int _shownCur = -1;
  final _curKey = GlobalKey();
  bool _info = false, _stats = false, _details = false;

  void _read() {
    _p = (e.grammar('problems') as Map<String, dynamic>?) ?? {};
    _rev = widget.ins.widget.revision;
    // (Harper still reading: ask again soon)
    _poll?.cancel();
    if ((_p['pending'] as int? ?? 0) > 0) {
      _poll = Timer(const Duration(milliseconds: 300), () {
        if (mounted) setState(_read);
      });
    }
  }

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }

  void _do(Map<String, Object?> args) {
    _p = (e.grammar('pane', args) as Map<String, dynamic>?) ?? _p;
    setState(() {});
    widget.ins.widget.onChanged();
  }

  @override
  Widget build(BuildContext context) {
    if (_rev != widget.ins.widget.revision || _p.isEmpty) _read();
    final look = LookScope.of(context);
    final tab = _p['tab'] as int? ?? 0;
    final report = _p['report'] as Map<String, dynamic>?;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        DSegmented(labels: widget.tabs, cur: 1, radius: 16, onPick: (i) => widget.ins.set('insp.tab', i)),
        const SizedBox(height: 6),
        DSegmented(labels: const ['Grammar', 'Readability'], cur: tab, onPick: (i) => _do({'do': 'tab', 'tab': i})),
        const SizedBox(height: 6),
        Expanded(child: tab == 1 && report != null ? _readability(look, report) : _grammar(look)),
      ],
    );
  }

  // ---- the Grammar side

  Widget _grammar(Look look) {
    final list = [for (final f in (_p['list'] as List? ?? [])) f as Map];
    final kinds = [for (final k in (_p['kinds'] as List? ?? [])) k as Map];
    final cur = _p['cur'] as int? ?? 0;
    final n = _p['count'] as int? ?? 0;
    final pending = (_p['pending'] as int? ?? 0) > 0;
    final head = <Widget>[
      Row(
        children: [
          Text('Problems', style: Look.font(19, look.text, bold: true)),
          const SizedBox(width: 8),
          Container(
            height: 22,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            decoration: BoxDecoration(color: n == 0 ? look.gray(0x8e) : const Color(0xFFC45A0C), borderRadius: BorderRadius.circular(11)),
            alignment: Alignment.center,
            child: Text('$n', style: Look.font(14, Colors.white, bold: true)),
          ),
          if (pending) ...[const SizedBox(width: 10), SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2, color: look.textDim))],
        ],
      ),
      const SizedBox(height: 8),
      // the kinds found, two to a row
      for (var i = 0; i < kinds.length; i += 2)
        Padding(
          padding: const EdgeInsets.only(bottom: 4),
          child: Row(
            children: [
              for (var j = i; j < i + 2; j++) ...[
                if (j > i) const SizedBox(width: 12),
                Expanded(
                  child: j < kinds.length
                      ? Row(
                          children: [
                            KindDot(_c(kinds[j]['color'])),
                            const SizedBox(width: 5),
                            Expanded(
                              child: Text(kinds[j]['name'] as String, maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(14.5, look.textDim)),
                            ),
                            Text('${kinds[j]['n']}', style: Look.font(14.5, look.textDim)),
                          ],
                        )
                      : const SizedBox(),
                ),
              ],
            ],
          ),
        ),
      if (_p['noDicts'] == true) _note(look, 'No spelling dictionaries are installed: Harper checks English spelling.'),
      if (_p['grammar'] == false) _note(look, 'Grammar is off (Settings > Grammar > Check grammar while typing).'),
      const SizedBox(height: 6),
      Container(height: 1, color: look.separator),
      const SizedBox(height: 8),
    ];
    // (keep the open card in view when it changes)
    if (cur != _shownCur && list.isNotEmpty) {
      // (not when the pane opens: its count and kinds stay in view)
      final first = _shownCur < 0;
      _shownCur = cur;
      if (!first) {
        WidgetsBinding.instance.addPostFrameCallback((_) {
          final ctx = _curKey.currentContext;
          if (ctx != null) Scrollable.ensureVisible(ctx, alignment: 0.05, duration: const Duration(milliseconds: 200));
        });
      }
    }
    return CustomScrollView(
      slivers: [
        SliverList(delegate: SliverChildListDelegate(head)),
        if (list.isEmpty)
          SliverToBoxAdapter(
            child: Padding(
              padding: const EdgeInsets.only(top: 20),
              child: Center(child: Text(pending ? 'Checking the document…' : 'No problems found.', style: Look.font(15, look.textDim))),
            ),
          ),
        SliverList(
          delegate: SliverChildBuilderDelegate(
            (ctx, i) => Padding(padding: const EdgeInsets.only(bottom: 8), child: _problem(look, list[i], i, i == cur)),
            childCount: list.length,
          ),
        ),
      ],
    );
  }

  Widget _note(Look look, String t) => Padding(
    padding: const EdgeInsets.only(top: 4),
    child: Text(t, style: Look.font(13, look.textDim).copyWith(height: 1.25)),
  );

  Widget _problem(Look look, Map f, int i, bool open) {
    final col = _c(f['color']);
    final border = look.light ? look.gray(0xd8) : look.gray(0x48);
    final fixes = [for (final x in (f['fixes'] as List? ?? [])) x as String];
    final labels = fixes.isEmpty && f['spelling'] == true ? [for (final g in (_p['guesses'] as List? ?? [])) g as String] : fixes;
    final ours = f['ours'] == true;
    final word = (f['word'] as String? ?? '').replaceAll('\n', ' ');
    return Container(
      key: open ? _curKey : null,
      decoration: BoxDecoration(
        color: look.light ? Colors.white : look.gray(0x2c),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: border),
      ),
      padding: const EdgeInsets.symmetric(horizontal: 12),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: open ? null : () => _do({'do': 'pick', 'i': i}),
            child: SizedBox(
              height: 40,
              child: Row(
                children: [
                  KindDot(col),
                  const SizedBox(width: 6),
                  if (open)
                    Expanded(
                      child: Text(f['name'] as String? ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(15.5, look.text, bold: true)),
                    )
                  else ...[
                    Flexible(
                      child: Text(f['name'] as String? ?? '', maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(15.5, look.text, bold: true)),
                    ),
                    const SizedBox(width: 6),
                    Expanded(
                      child: Text(word, maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(15.5, look.textDim)),
                    ),
                  ],
                  const SizedBox(width: 6),
                  CustomPaint(
                    size: const Size(14, 14),
                    painter: TouchChevron(look.textDim, down: open),
                  ),
                ],
              ),
            ),
          ),
          if (open) ...[
            Text(f['message'] as String? ?? '', style: Look.font(15, look.text).copyWith(height: 1.3)),
            const SizedBox(height: 8),
            // the words around it
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: look.field,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: border.withValues(alpha: 0.6)),
              ),
              child: Text.rich(
                TextSpan(
                  children: [
                    TextSpan(text: f['before'] as String? ?? '', style: Look.font(14.5, look.textDim)),
                    TextSpan(
                      text: word.isEmpty ? '‸' : word,
                      style: Look.font(14.5, col, bold: true).copyWith(backgroundColor: col.withValues(alpha: 0.14)),
                    ),
                    TextSpan(text: f['after'] as String? ?? '', style: Look.font(14.5, look.textDim)),
                  ],
                ),
                style: const TextStyle(height: 1.35),
              ),
            ),
            const SizedBox(height: 8),
            // fixes, then Ignore
            Wrap(
              spacing: 8,
              runSpacing: 8,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                for (final (j, g) in labels.take(6).indexed) _Pill(g, col, () => _do({'do': 'change', 'j': j})),
                if (labels.isEmpty && !ours) Text(f['spelling'] == true ? 'No guesses found' : 'No suggestions', style: Look.font(14.5, look.textDim)),
                _Outline('Ignore', () => _do({'do': 'ignore'})),
              ],
            ),
            Wrap(
              spacing: 12,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                if (ours)
                  _Link('Hide These Highlights', () => _do({'do': 'rule'}), size: 14)
                else if (f['spelling'] != true) ...[
                  _Link('Ignore Rule', () => _do({'do': 'rule'}), size: 14),
                  Text(f['title'] as String? ?? '', style: Look.font(13.5, look.textDim)),
                ] else
                  _Link('Add to Dictionary', () => _do({'do': 'learn'}), size: 14),
              ],
            ),
            const SizedBox(height: 6),
          ],
        ],
      ),
    );
  }

  // ---- the Readability side

  Widget _card(Look look, Color c, List<Widget> kids, {VoidCallback? onTap}) {
    final body = Container(
      margin: const EdgeInsets.only(bottom: 6),
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
      decoration: BoxDecoration(
        color: c.withValues(alpha: look.light ? 0.13 : 0.22),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: c.withValues(alpha: 0.55)),
      ),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: kids),
    );
    return onTap == null ? body : GestureDetector(behavior: HitTestBehavior.opaque, onTap: onTap, child: body);
  }

  /// A count, its line (wrapping), and an eye when it has one.
  Widget _line(Look look, int n, Color c, String text, {bool? shown, String? kind, double size = 15}) => Row(
    crossAxisAlignment: CrossAxisAlignment.center,
    children: [
      _Count(n, shown == false ? c.withValues(alpha: 0.5) : c),
      const SizedBox(width: 8),
      Expanded(
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Text(text, style: Look.font(size, look.text).copyWith(height: 1.25)),
        ),
      ),
      if (shown != null && kind != null) _Eye(shown, () => _do({'do': 'toggle', 'kind': kind, 'show': !shown})),
    ],
  );

  Widget _readability(Look look, Map<String, dynamic> r) {
    final sep = Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Container(height: 1, color: look.separator),
    );
    final wk = r['weakeners'] as Map<String, dynamic>;
    final simpler = r['simpler'] as Map<String, dynamic>;
    final hidden = wk['hidden'] as int? ?? 0;
    Widget disclosure(String title, bool open, VoidCallback onTap) => GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: SizedBox(
        height: 40,
        child: Row(
          children: [
            CustomPaint(
              size: const Size(14, 14),
              painter: TouchChevron(look.textDim, down: open),
            ),
            const SizedBox(width: 8),
            Text(title, style: Look.font(15, look.text, bold: true)),
          ],
        ),
      ),
    );
    return SingleChildScrollView(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Text('Readability', style: Look.font(19, look.text, bold: true)),
              _InfoButton(open: _info, onTap: () => setState(() => _info = !_info)),
            ],
          ),
          if (_info) ...[_InfoText(r['info'] as String? ?? ''), const SizedBox(height: 6)],
          Text(r['gradeText'] as String? ?? '', style: Look.font(25, _c(r['gradeColor']))),
          const SizedBox(height: 4),
          Text(r['verdictLine'] as String? ?? '', style: Look.font(15, look.textDim)),
          sep,
          Text('Words: ${r['words']}', style: Look.font(15, look.text)),
          disclosure('More stats', _stats, () => setState(() => _stats = !_stats)),
          if (_stats)
            for (final s in (r['stats'] as List))
              Padding(
                padding: const EdgeInsets.only(left: 22, bottom: 4),
                child: Row(
                  children: [
                    SizedBox(width: 120, child: Text(s[0] as String, style: Look.font(14.5, look.textDim))),
                    Text(s[1] as String, style: Look.font(14.5, look.text)),
                  ],
                ),
              ),
          sep,
          // sentences
          for (final s in (r['sentences'] as List))
            _card(look, _c(s['color']), [_line(look, s['n'] as int, _c(s['color']), s['line'] as String, shown: s['shown'] as bool, kind: s['kind'] as String)]),
          // writing issues (Harper and the spell checker): a tap goes to the Grammar side
          _card(look, _c(r['writingColor']), [_line(look, r['writing'] as int, _c(r['writingColor']), r['writingLine'] as String)], onTap: () => _do({'do': 'writing'})),
          // weakeners: a total, and a line each
          _card(look, _c(wk['color']), [
            _line(look, wk['total'] as int, _c(wk['color']), wk['line'] as String),
            disclosure(hidden > 0 ? 'Details ($hidden hidden)' : 'Details', _details, () => setState(() => _details = !_details)),
            if (_details)
              for (final k in (wk['lines'] as List)) _line(look, k['n'] as int, _c(k['color']), k['line'] as String, shown: k['shown'] as bool, kind: k['kind'] as String, size: 14.5),
          ]),
          // plainer words
          _card(look, _c(simpler['color']), [_line(look, simpler['n'] as int, _c(simpler['color']), simpler['line'] as String, shown: simpler['shown'] as bool, kind: 'Simpler')]),
          sep,
          Text('Tap a highlight in the text to see what to change.', style: Look.font(14, look.textDim).copyWith(height: 1.25)),
          const SizedBox(height: 16),
        ],
      ),
    );
  }
}

// ------------------------------------------------------------------ Settings > Grammar

/// Settings > Grammar (grammar_ui::settings_tab): Check grammar while typing, the English
/// dialect, Harper's rules in its groups (closed at first, open while finding), and the user's
/// dictionary. As the other tabs' touch style: titled cards of rows.
class GrammarSettings extends StatefulWidget {
  const GrammarSettings({super.key, required this.engine});
  final Engine engine;
  @override
  State<GrammarSettings> createState() => _GrammarSettingsState();
}

class _GrammarSettingsState extends State<GrammarSettings> {
  Map<String, dynamic> _s = {};
  Timer? _poll;
  final _find = TextEditingController();
  final _word = TextEditingController();
  final Set<int> _open = {};

  @override
  void initState() {
    super.initState();
    _read();
  }

  void _read() {
    _s = (widget.engine.grammar('settings') as Map<String, dynamic>?) ?? {};
    // (Harper's rules load on their own thread the first time)
    _poll?.cancel();
    if (_s['loading'] == true) {
      _poll = Timer(const Duration(milliseconds: 300), () {
        if (mounted) setState(_read);
      });
    }
  }

  void _set(Map<String, Object?> v) => setState(() => _s = (widget.engine.grammar('set', v) as Map<String, dynamic>?) ?? _s);

  @override
  void dispose() {
    _poll?.cancel();
    _find.dispose();
    _word.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final dialects = [for (final d in (_s['dialects'] as List? ?? [])) d as String];
    final dialect = (_s['dialect'] as int? ?? 0).clamp(0, math.max(0, dialects.length - 1)).toInt();
    final needle = _find.text.trim().toLowerCase();
    final groups = [for (final g in (_s['groups'] as List? ?? [])) g as Map];
    final words = [for (final w in (_s['words'] as List? ?? [])) w as String];
    final kids = <Widget>[
      const DSectionTitle('Grammar'),
      DCheckbox(on: _s['grammar'] == true, label: 'Check grammar while typing', onChanged: (v) => _set({'grammar': v})),
      const DNote('Grammar and style by Harper. It runs on this device: nothing you write leaves it.'),
      const DSeparator(),
      Row(
        children: [
          Expanded(
            child: Text('English', maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(16, look.text)),
          ),
          DCombo<int>(
            width: 190,
            text: dialects.isEmpty ? '' : dialects[dialect],
            items: () => [for (final (i, d) in dialects.indexed) DChoice(d, i, on: i == dialect)],
            onPick: (i) => _set({'dialect': i}),
          ),
        ],
      ),
      const DSectionTitle('Rules'),
      if (_s['loading'] == true)
        Row(
          children: [
            SizedBox(width: 16, height: 16, child: CircularProgressIndicator(strokeWidth: 2, color: look.textDim)),
            const SizedBox(width: 10),
            Text('Loading Harper’s rules…', style: Look.font(16, look.text)),
          ],
        )
      else ...[
        Row(
          children: [
            Expanded(child: Text('${_s['count']} of ${_s['total']} on', style: Look.font(16, look.textDim))),
            DButton(onTap: _s['customized'] == true ? () => _set({'restore': true}) : null, child: const Text('Restore Defaults')),
          ],
        ),
        DTextField(controller: _find, hint: 'Find a rule', onChanged: (_) => setState(() {})),
      ],
    ];
    for (final (gi, g) in groups.indexed) {
      final rules = [for (final r in (g['rules'] as List)) r as Map];
      final shown = needle.isEmpty
          ? rules
          : [
              for (final r in rules)
                if ((r['label'] as String).toLowerCase().contains(needle) || (r['desc'] as String).toLowerCase().contains(needle)) r,
            ];
      if (shown.isEmpty) continue;
      final open = _open.contains(gi) || needle.isNotEmpty;
      kids.add(const DSeparator());
      kids.add(DDisclosure(title: '${g['label']}  (${g['on']}/${rules.length})', open: open, onToggle: () => setState(() => _open.contains(gi) ? _open.remove(gi) : _open.add(gi))));
      if (!open) continue;
      if ((g['desc'] as String? ?? '').isNotEmpty) {
        kids.add(
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 4),
            child: Text(g['desc'] as String, style: Look.font(13.5, look.textDim).copyWith(height: 1.25)),
          ),
        );
      }
      kids.add(
        Wrap(
          spacing: 8,
          runSpacing: 6,
          children: [
            DButton(onTap: () => _set({'group': gi, 'on': true}), child: const Text('Turn All On')),
            DButton(onTap: () => _set({'group': gi, 'on': false}), child: const Text('Turn All Off')),
          ],
        ),
      );
      for (final r in shown) {
        kids.add(_RuleRow(r: r, onChanged: (v) => _set({'rule': r['name'], 'on': v})));
      }
    }
    kids.addAll([
      const DSectionTitle('Dictionary'),
      Row(
        children: [
          Expanded(
            child: DTextField(controller: _word, hint: 'Add a word', onChanged: (_) => setState(() {}), onSubmitted: _addWord),
          ),
          const SizedBox(width: 8),
          DButton(onTap: _word.text.trim().isEmpty ? null : _addWord, child: const Text('Add')),
        ],
      ),
      if (words.isEmpty) Text('No words yet.', style: Look.font(16, look.textDim)),
      for (final w in words)
        Row(
          children: [
            Expanded(
              child: Text(w, maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(16, look.text)),
            ),
            DButton(onTap: () => _set({'forget': w}), child: const Text('Remove')),
          ],
        ),
      const DNote('Words Learn Spelling and Add to Dictionary keep (Letters only).'),
    ]);
    return EguiColumn(children: kids);
  }

  void _addWord() {
    final w = _word.text.trim();
    if (w.isEmpty) return;
    _word.clear();
    _set({'learn': w});
  }
}

/// One of Harper's rules: its name and what it checks (the desktop's hover text), a switch.
class _RuleRow extends StatelessWidget {
  const _RuleRow({required this.r, required this.onChanged});
  final Map r;
  final void Function(bool) onChanged;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final locked = r['locked'] == true;
    final on = r['on'] == true;
    final desc = locked ? 'Spelling uses the system dictionaries (Check spelling while typing).' : r['desc'] as String? ?? '';
    return Opacity(
      opacity: locked ? 0.5 : 1,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: locked ? null : () => onChanged(!on),
        child: Padding(
          padding: const EdgeInsets.symmetric(vertical: 8),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(r['label'] as String? ?? '', maxLines: 2, overflow: TextOverflow.ellipsis, style: Look.font(16, look.text).copyWith(height: 1.2)),
                    if (desc.isNotEmpty) ...[const SizedBox(height: 2), Text(desc, maxLines: 3, overflow: TextOverflow.ellipsis, style: Look.font(13, look.textDim).copyWith(height: 1.25))],
                  ],
                ),
              ),
              const SizedBox(width: 10),
              IgnorePointer(
                child: DToggle(on: on, onChanged: (_) {}),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

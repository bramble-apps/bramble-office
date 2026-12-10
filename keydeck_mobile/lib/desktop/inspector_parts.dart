// The inspector's frames shared with the windows (Letters' inspector.dart): the popover frame,
// the radio button, and the phone layout's bottom sheet.
import 'dart:math' as math;

import 'package:flutter/material.dart';

import 'touch_menu.dart';
import 'widgets.dart';

/// A popover under `anchor` (egui's popup frame), holding `child`.
/// `fit`: too tall for the room, it's drawn smaller to fit rather than scrolling.
Future<T?> showDesktopPopover<T>(BuildContext context, Rect anchor, {required double width, required Widget Function(BuildContext ctx) child, double? maxHeight, bool centered = false, bool fit = false}) {
  final w = width;
  final look = LookScope.of(context);
  // (in the scaled overlay's points: Settings > Scaling)
  anchor = inOverlay(context, anchor);
  return showDialog<T>(
    context: context,
    barrierColor: Colors.transparent,
    // (placed in the whole screen's points, the system bars allowed for below)
    useSafeArea: false,
    builder: (ctx) {
      final mq = MediaQuery.of(ctx);
      final screen = mq.size;
      // (`width` with the desktop's 6-point margins; the touch frame's are 10 inside a half-point rim)
      final width = w + 9;
      // (clear of the system's navigation bar)
      final room = screen.height - mq.padding.bottom - anchor.bottom - 12;
      final above = room < 220 && anchor.top - mq.padding.top > room;
      return Stack(children: [
        Positioned(
          left: centered ? centeredX(anchor, width, screen.width, 8, math.max(8.0, screen.width - width - 8)) : anchor.left.clamp(8.0, math.max(8.0, screen.width - width - 8)),
          top: above ? null : anchor.bottom + 2,
          bottom: above ? screen.height - anchor.top + 2 : null,
          width: width,
          child: ConstrainedBox(
            constraints: BoxConstraints(maxHeight: maxHeight ?? (above ? anchor.top - mq.padding.top - 12 : room)),
            child: LookScope(
              look: look,
              // (framed like the touch menus: large corners, a soft shadow)
              child: Material(
                type: MaterialType.transparency,
                child: () {
                  Widget panel(Widget content) => Container(
                        decoration: TouchMenu.panel(look),
                        child: ClipRRect(borderRadius: BorderRadius.circular(TouchMenu.radius), child: Padding(padding: const EdgeInsets.all(10), child: content)),
                      );
                  // the whole panel smaller when it doesn't fit (its full size laid out, then shrunk)
                  if (fit) return FittedBox(fit: BoxFit.scaleDown, alignment: Alignment.topCenter, child: SizedBox(width: width, child: panel(Builder(builder: (inner) => child(inner)))));
                  return panel(SingleChildScrollView(child: Builder(builder: (inner) => child(inner))));
                }(),
              ),
            ),
          ),
        ),
      ]);
    },
  );
}

Rect rectOf(BuildContext context) {
  final box = context.findRenderObject() as RenderBox;
  return box.localToGlobal(Offset.zero) & box.size;
}

/// The phone layout's inspector: a sheet from the bottom with the Bible viewer's dock motion
/// (no glass): it opens to a little under half the room (260 ms, easing out), drags up to full
/// height or down to close, a flick carrying it to the next resting place; dragging anywhere
/// but a list moves it, and scrolling a list up first raises it to full height. Its resting
/// places are parts of the room it has, so when that changes (the on-screen keyboard, turning
/// the phone) it keeps the same share of it rather than its height (#17). A round ✕ at its top
/// right closes it, as on Pages for iPhone.
class InspectorSheet extends StatefulWidget {
  const InspectorSheet({super.key, required this.open, required this.onClose, required this.child, this.onRest, this.keepBuilt = false});
  final bool open;

  /// Dragged (or flicked) down shut, or its ✕ tapped.
  final VoidCallback onClose;
  final Widget child;

  /// Come to rest open: its top edge, in global coordinates (what's under it can move into
  /// view above it).
  final ValueChanged<double>? onRest;

  /// Shut: kept built offstage, so what it holds stays as it was for the next opening.
  final bool keepBuilt;
  @override
  State<InspectorSheet> createState() => _InspectorSheetState();
}

class _InspectorSheetState extends State<InspectorSheet> with SingleTickerProviderStateMixin {
  late final _h = AnimationController.unbounded(vsync: this)..addStatusListener(_settled);
  double _available = 600;
  bool _started = false;

  /// Where it rests: 0 shut, 1 the medium height, 2 full height.
  int _rest = 0;

  /// While it's dragged or moving: the height it's laid out at (full), so only a translation
  /// changes each frame (no layout of what's in it); null at rest (laid out at its height).
  double? _layoutH;
  bool _dragging = false;

  void _moving() {
    if (_layoutH == null) setState(() => _layoutH = _large);
  }

  void _settled([AnimationStatus? s]) {
    if (!_dragging && !_h.isAnimating && _layoutH != null && mounted) setState(() => _layoutH = null);
    if (!_dragging && !_h.isAnimating && _rest > 0 && mounted) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        final box = context.findRenderObject() as RenderBox?;
        if (!mounted || box == null || !box.hasSize || _rest == 0) return;
        widget.onRest?.call(box.localToGlobal(Offset(0, box.size.height - _h.value)).dy);
      });
    }
  }

  // (a little under half, as Pages on iPhone leaves the page's upper part in view)
  double get _medium => math.max(200.0, _available * 0.45);
  double get _large => _available - 8;
  double _heightOf(int rest) => rest == 2 ? _large : (rest == 1 ? math.min(_medium, _large) : 0);

  @override
  void didUpdateWidget(InspectorSheet old) {
    super.didUpdateWidget(old);
    if (old.open != widget.open) _go(widget.open ? 1 : 0);
  }

  @override
  void dispose() {
    _h.dispose();
    super.dispose();
  }

  void _go(int rest) {
    _rest = rest;
    _animateTo(_heightOf(rest));
  }

  void _animateTo(double t) {
    _moving();
    _h.animateTo(t, duration: const Duration(milliseconds: 260), curve: Curves.easeOutCubic);
  }

  void _dragStart(DragStartDetails d) {
    _dragging = true;
    _moving();
  }

  void _drag(DragUpdateDetails d) => _h.value = (_h.value - d.delta.dy).clamp(0.0, _large);

  void _dragEnd(DragEndDetails d) {
    _dragging = false;
    // (let go where it rests: no animation to end, laid out at its height now)
    WidgetsBinding.instance.addPostFrameCallback((_) => _settled());
    final v = d.primaryVelocity ?? 0;
    final h = _h.value;
    int target;
    if (v > 600) {
      target = h > _medium + 20 ? 1 : 0;
    } else if (v < -600) {
      target = h < _medium - 20 ? 1 : 2;
    } else {
      target = [0, 1, 2].reduce((a, b) => (_heightOf(a) - h).abs() < (_heightOf(b) - h).abs() ? a : b);
    }
    if (target == 0) {
      _shut();
    } else {
      _go(target);
    }
  }

  /// Down shut, then the owner is told.
  void _shut() {
    _rest = 0;
    _moving();
    _h.animateTo(0, duration: const Duration(milliseconds: 220), curve: Curves.easeOutCubic).whenComplete(() {
      if (mounted && widget.open) widget.onClose();
    });
  }

  /// The room changed (the keyboard came or went, the phone turned): the same resting place
  /// in the new room.
  void _refit() {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _dragging || _rest == 0) return;
      final t = _heightOf(_rest);
      if ((_h.value - t).abs() < 0.5) return;
      if (_h.isAnimating) {
        _animateTo(t);
      } else {
        _h.value = t;
        _settled();
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return LayoutBuilder(builder: (ctx, box) {
      final was = _available;
      _available = box.maxHeight;
      if (!_started) {
        _started = true;
        if (widget.open) WidgetsBinding.instance.addPostFrameCallback((_) => _go(1));
      } else if ((was - _available).abs() > 0.5) {
        _refit();
      }
      return AnimatedBuilder(
        animation: _h,
        builder: (ctx, child) {
          final h = _h.value;
          if (h <= 0.5) return widget.keepBuilt ? Offstage(child: SizedBox(height: math.max(_medium, 120), child: child)) : const SizedBox.shrink();
          // moving: laid out full height once and slid (a translation of a cached layer); at
          // rest, laid out at its height (its lists end at the screen's foot)
          final lh = math.max(_layoutH ?? h, h);
          return Stack(children: [
            // (laid out at least 120 tall and clipped, so its first frames opening don't overflow)
            Positioned(
              left: 0,
              right: 0,
              bottom: 0,
              height: lh,
              child: Transform.translate(
                offset: Offset(0, lh - h),
                child: RepaintBoundary(child: ClipRect(child: OverflowBox(alignment: Alignment.topCenter, minHeight: 0, maxHeight: math.max(lh, 120), child: child!))),
              ),
            ),
          ]);
        },
        child: Container(
          decoration: BoxDecoration(
            color: touchBackground(look),
            borderRadius: const BorderRadius.vertical(top: Radius.circular(kTouchRadius)),
            boxShadow: [BoxShadow(color: Color(look.light ? 0x22000000 : 0x66000000), blurRadius: 16, offset: const Offset(0, -2))],
          ),
          // dragging anywhere but a list moves the sheet; the lists scroll as usual
          child: GestureDetector(
            behavior: HitTestBehavior.translucent,
            onVerticalDragStart: _dragStart,
            onVerticalDragUpdate: _drag,
            onVerticalDragEnd: _dragEnd,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              // the grabber, and the ✕ at the right (Pages on iPhone: a round button)
              SizedBox(
                height: 40,
                child: Stack(children: [
                  Align(alignment: const Alignment(0, -0.55), child: Container(width: 36, height: 5, decoration: BoxDecoration(color: look.weakText, borderRadius: BorderRadius.circular(2.5)))),
                  Positioned(
                    right: 10,
                    top: 6,
                    child: Semantics(
                      button: true,
                      label: 'Close',
                      child: GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: _shut,
                        child: Padding(
                          padding: const EdgeInsets.all(2),
                          child: Container(
                            width: 30,
                            height: 30,
                            decoration: BoxDecoration(shape: BoxShape.circle, color: look.weakText.withValues(alpha: 0.22)),
                            child: Icon(Icons.close_rounded, size: 18, color: look.light ? const Color(0xFF3C3C43) : const Color(0xFFEBEBF5)),
                          ),
                        ),
                      ),
                    ),
                  ),
                ]),
              ),
              Expanded(
                child: NotificationListener<ScrollNotification>(
                  // a list scrolled up while the sheet rests lower: the sheet rises first
                  onNotification: (n) {
                    if (n is ScrollUpdateNotification && n.dragDetails != null && (n.scrollDelta ?? 0) > 0 && _h.value < _large - 1 && !_h.isAnimating) _go(2);
                    return false;
                  },
                  child: Padding(padding: const EdgeInsets.fromLTRB(12, 0, 12, 12), child: widget.child),
                ),
              ),
            ]),
          ),
        ),
      );
    });
  }
}

/// The phone layout's Format sheet and the on-screen keyboard, one at a time (Pages on
/// iPhone; #17): a document opened, made or come back to from the chooser comes up with the
/// sheet shut; the keyboard coming up for the document shuts the sheet; the sheet opening puts
/// the keyboard away. A field in the sheet itself keeps both (its keyboard, the sheet above it).
class SheetAndKeyboard {
  String? _doc;
  bool _keyboard = false, _sheet = false;

  /// The Format sheet is up in the phone layout: the views don't call the keyboard back then.
  static bool sheetUp = false;

  /// From the screen's build: `doc` names what's open (a new one shuts the sheet).
  void check(BuildContext context, {required bool compact, required bool sheetOpen, required String doc, required VoidCallback hideSheet}) {
    final keyboard = MediaQuery.viewInsetsOf(context).bottom > 0;
    final newDoc = _doc != null && doc != _doc;
    final keyboardCame = keyboard && !_keyboard, sheetCame = sheetOpen && !_sheet;
    _doc = doc;
    _keyboard = keyboard;
    _sheet = sheetOpen;
    sheetUp = compact && sheetOpen;
    if (!compact) return;
    final focus = FocusManager.instance.primaryFocus?.context;
    final inSheet = focus != null && focus.findAncestorWidgetOfExactType<InspectorSheet>() != null;
    if (sheetOpen && (newDoc || (keyboardCame && !inSheet))) {
      sheetUp = false;
      WidgetsBinding.instance.addPostFrameCallback((_) => hideSheet());
    } else if (sheetCame && keyboard && !inSheet) {
      FocusManager.instance.primaryFocus?.unfocus();
    }
  }
}

// Settings > Shortcuts, as the desktop's (kn-ui/src/keys.rs `page`), for a hardware keyboard:
// every menu command by menu, searchable, with its shortcut; tap one and press keys to give it
// another (Ctrl, Shift, Alt or Meta pressed on its own waits for the key it goes with; Esc
// cancels), Clear for none, Restore Default for one or Restore Defaults for all. A combination
// another command has asks first (Swap / Replace / Cancel), as do the app's own keys and the
// system's habits; keys that would break typing are refused. The engine keeps the shortcuts in
// the app's settings file as the desktop does (key:<command>=<shortcut> lines) and checks them
// (kn_ui::keys data / act); its window state's "keys" is what this page shows.
//
// Also: [chordOf], a hardware key press as the menus write it ("Ctrl+Shift+K"), which the
// document views send to the engine's <app>_shortcut so a custom shortcut fires (and its
// character isn't typed too).
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'icons.dart';
import 'look.dart';
import 'widgets.dart';

/// The names the menus give keys that aren't characters (kn_ui::keys Chord::parse's).
final Map<LogicalKeyboardKey, String> _keyNames = {
  LogicalKeyboardKey.arrowLeft: 'Left', LogicalKeyboardKey.arrowRight: 'Right', LogicalKeyboardKey.arrowUp: 'Up',
  LogicalKeyboardKey.arrowDown: 'Down', LogicalKeyboardKey.enter: 'Enter', LogicalKeyboardKey.numpadEnter: 'Enter',
  LogicalKeyboardKey.escape: 'Esc', LogicalKeyboardKey.tab: 'Tab', LogicalKeyboardKey.backspace: 'Backspace',
  LogicalKeyboardKey.delete: 'Delete', LogicalKeyboardKey.home: 'Home', LogicalKeyboardKey.end: 'End',
  LogicalKeyboardKey.pageUp: 'PageUp', LogicalKeyboardKey.pageDown: 'PageDown', LogicalKeyboardKey.space: 'Space',
  LogicalKeyboardKey.insert: 'Insert',
  for (final (i, k) in [
    LogicalKeyboardKey.f1, LogicalKeyboardKey.f2, LogicalKeyboardKey.f3, LogicalKeyboardKey.f4, LogicalKeyboardKey.f5,
    LogicalKeyboardKey.f6, LogicalKeyboardKey.f7, LogicalKeyboardKey.f8, LogicalKeyboardKey.f9, LogicalKeyboardKey.f10,
    LogicalKeyboardKey.f11, LogicalKeyboardKey.f12, LogicalKeyboardKey.f13, LogicalKeyboardKey.f14, LogicalKeyboardKey.f15,
    LogicalKeyboardKey.f16, LogicalKeyboardKey.f17, LogicalKeyboardKey.f18, LogicalKeyboardKey.f19, LogicalKeyboardKey.f20,
  ].indexed)
    k: 'F${i + 1}',
};

/// Ctrl, Shift, Alt, Meta and the lock keys on their own: never a shortcut by themselves.
bool isModifierKey(LogicalKeyboardKey k) => _modifiers.contains(k);

final _modifiers = <LogicalKeyboardKey>{
      LogicalKeyboardKey.shiftLeft, LogicalKeyboardKey.shiftRight, LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.controlRight,
      LogicalKeyboardKey.altLeft, LogicalKeyboardKey.altRight, LogicalKeyboardKey.metaLeft, LogicalKeyboardKey.metaRight,
      LogicalKeyboardKey.capsLock, LogicalKeyboardKey.numLock, LogicalKeyboardKey.scrollLock, LogicalKeyboardKey.fn,
      LogicalKeyboardKey.shift, LogicalKeyboardKey.control, LogicalKeyboardKey.alt, LogicalKeyboardKey.meta, LogicalKeyboardKey.altGraph,
    };

/// A key press as the menus write it ("Ctrl+Alt+K", "Alt+/", "F5"; Meta counts as Ctrl, as the
/// documents' keys take it); null for a modifier on its own or a key with no name.
String? chordOf(KeyEvent e) {
  final k = e.logicalKey;
  if (isModifierKey(k)) return null;
  var name = _keyNames[k];
  if (name == null) {
    final label = k.keyLabel;
    if (label.isEmpty || label.runes.length != 1) return null;
    name = label.toUpperCase();
  }
  final hk = HardwareKeyboard.instance;
  return [if (hk.isControlPressed || hk.isMetaPressed) 'Ctrl', if (hk.isAltPressed) 'Alt', if (hk.isShiftPressed) 'Shift', name].join('+');
}

/// A shortcut field is waiting for keys: the app's own key handlers leave the presses to it
/// (Keydeck's slide view listens to the keyboard as a whole).
bool recordingShortcut = false;

/// Whether a press could be a menu shortcut at all (with Ctrl or Alt, or a function key): the
/// document views ask the engine about these first.
bool maybeShortcut(KeyEvent e) {
  final hk = HardwareKeyboard.instance;
  if (hk.isControlPressed || hk.isMetaPressed || hk.isAltPressed) return true;
  final n = _keyNames[e.logicalKey];
  return n != null && n.startsWith('F') && n.length > 1;
}

/// The Shortcuts tab's page. `keys` is the settings window's "keys" ({commands, changed,
/// pending}); `act` sends a change ({op, name, chord}) as the setting "keys".
class ShortcutsSection extends StatefulWidget {
  const ShortcutsSection({super.key, required this.keys, required this.act, this.leading = const []});
  final Map<String, dynamic> keys;
  final void Function(Map<String, Object?> change) act;

  /// Rows over the list (Values: what Enter does in a cell).
  final List<Widget> leading;

  @override
  State<ShortcutsSection> createState() => _ShortcutsSectionState();
}

class _ShortcutsSectionState extends State<ShortcutsSection> {
  final _query = TextEditingController();
  final _recFocus = FocusNode(debugLabel: 'shortcut field');

  /// The command whose field waits for keys.
  String? _recording;

  /// Menus opened on the page.
  static final _open = <String>{};

  @override
  void dispose() {
    recordingShortcut = false;
    _query.dispose();
    _recFocus.dispose();
    super.dispose();
  }

  void _record(String? name) {
    recordingShortcut = name != null;
    setState(() => _recording = name);
    if (name != null) {
      _recFocus.requestFocus();
    } else {
      _recFocus.unfocus();
    }
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    final name = _recording;
    if (name == null) return KeyEventResult.ignored;
    if (e is KeyUpEvent) return KeyEventResult.handled;
    // (a modifier on its own: wait for the key it goes with)
    if (isModifierKey(e.logicalKey)) return KeyEventResult.handled;
    final hk = HardwareKeyboard.instance;
    if (e.logicalKey == LogicalKeyboardKey.escape && !hk.isControlPressed && !hk.isAltPressed && !hk.isShiftPressed && !hk.isMetaPressed) {
      _record(null);
      return KeyEventResult.handled;
    }
    final c = chordOf(e);
    if (c == null) return KeyEventResult.handled;
    _record(null);
    widget.act({'op': 'press', 'name': name, 'chord': c});
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final cmds = [for (final c in (widget.keys['commands'] as List? ?? const [])) c as Map<String, dynamic>];
    final changed = widget.keys['changed'] as int? ?? 0;
    final pending = widget.keys['pending'] as Map<String, dynamic>?;
    final q = _query.text.trim().toLowerCase();
    final menus = <String>[];
    for (final c in cmds) {
      final m = c['menu'] as String;
      if (!menus.contains(m)) menus.add(m);
    }
    bool matches(Map<String, dynamic> c) =>
        q.isEmpty || (c['label'] as String).toLowerCase().contains(q) || (c['menu'] as String).toLowerCase().contains(q) || ((c['shortcut'] as String?) ?? '').toLowerCase().contains(q);
    final out = <Widget>[
      ...widget.leading,
      // the search field and Restore Defaults (for all)
      Padding(
        padding: const EdgeInsets.only(bottom: 6),
        child: Wrap(spacing: 8, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
          ConstrainedBox(
            constraints: const BoxConstraints(minWidth: 180, maxWidth: 320),
            child: SizedBox(
              height: 40,
              child: TextField(
                controller: _query,
                onChanged: (_) => setState(() {}),
                style: Look.font(16, look.text),
                cursorColor: look.accent,
                decoration: InputDecoration(
                  isDense: true,
                  hintText: 'Search',
                  hintStyle: Look.font(16, look.textDim),
                  filled: true,
                  fillColor: touchFill(look),
                  prefixIcon: Padding(padding: const EdgeInsets.all(10), child: DesktopIcon(DIcon.search, size: 18, color: look.textDim)),
                  prefixIconConstraints: const BoxConstraints(minWidth: 38, minHeight: 38),
                  contentPadding: const EdgeInsets.symmetric(vertical: 10),
                  border: OutlineInputBorder(borderRadius: BorderRadius.circular(12), borderSide: BorderSide.none),
                ),
              ),
            ),
          ),
          DButton(onTap: changed > 0 ? () => widget.act({'op': 'resetAll'}) : null, child: const Text('Restore Defaults')),
        ]),
      ),
      DNote(changed == 0 ? 'Tap a shortcut, then press the new keys on a keyboard (Esc cancels).' : 'Tap a shortcut, then press the new keys on a keyboard (Esc cancels). $changed ${changed == 1 ? 'shortcut' : 'shortcuts'} changed.'),
      const SizedBox(height: 8),
    ];
    var shown = 0;
    for (final m in menus) {
      final rows = [for (final c in cmds) if (c['menu'] == m && matches(c)) c];
      if (rows.isEmpty) continue;
      shown += rows.length;
      final busy = rows.any((c) => c['name'] == _recording || (pending != null && pending['name'] == c['name']));
      final open = q.isNotEmpty || busy || _open.contains(m);
      final custom = rows.where((c) => c['custom'] == true).length;
      out.add(_Card(children: [
        _Header(title: m, open: open, custom: custom, onTap: q.isEmpty && !busy ? () => setState(() => open ? _open.remove(m) : _open.add(m)) : null),
        if (open)
          for (final c in rows) ...[
            _Row(c: c, recording: _recording == c['name'], onField: () => _record(_recording == c['name'] ? null : c['name'] as String), act: (op) {
              if (op == 'clear') _record(null);
              widget.act({'op': op, 'name': c['name']});
            }),
            if (pending != null && pending['name'] == c['name']) _Prompt(p: pending, act: (op) => widget.act({'op': op})),
          ],
      ]));
      out.add(const SizedBox(height: kTouchGap));
    }
    if (shown == 0) out.add(Padding(padding: const EdgeInsets.all(8), child: Text('No commands match “${_query.text.trim()}”.', style: Look.font(15, look.textDim))));
    // (the field waiting for keys takes the keyboard's presses)
    return Focus(
      focusNode: _recFocus,
      onKeyEvent: _key,
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: out),
    );
  }
}

/// A menu's rows on a card.
class _Card extends StatelessWidget {
  const _Card({required this.children});
  final List<Widget> children;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return Container(
      decoration: BoxDecoration(color: touchCard(look), borderRadius: BorderRadius.circular(kTouchRadius)),
      padding: const EdgeInsets.symmetric(horizontal: kTouchPad),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        for (final (i, c) in children.indexed) ...[if (i > 0) Container(height: 0.7, color: look.separator), c],
      ]),
    );
  }
}

/// A menu's header: its name in bold, how many are custom, ⌄ open or › shut.
class _Header extends StatelessWidget {
  const _Header({required this.title, required this.open, required this.custom, this.onTap});
  final String title;
  final bool open;
  final int custom;
  final VoidCallback? onTap;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    return GestureDetector(
      behavior: HitTestBehavior.opaque,
      onTap: onTap,
      child: SizedBox(
        height: 48,
        child: Row(children: [
          Expanded(child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: Look.font(16, look.text, bold: true))),
          if (custom > 0) Padding(padding: const EdgeInsets.only(right: 10), child: Text('$custom changed', style: Look.font(13, look.textDim))),
          CustomPaint(size: const Size(14, 14), painter: TouchChevron(look.textDim, down: open)),
        ]),
      ),
    );
  }
}

/// One command: its name, its shortcut field, and Restore Default when it has a custom one
/// (Clear while the field waits for keys). On a narrow screen the field goes under the name.
class _Row extends StatelessWidget {
  const _Row({required this.c, required this.recording, required this.onField, required this.act});
  final Map<String, dynamic> c;
  final bool recording;
  final VoidCallback onField;
  final void Function(String op) act;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final cur = c['shortcut'] as String?;
    final custom = c['custom'] == true;
    final field = _Press(
      onTap: onField,
      builder: (down) => Container(
        width: 150,
        height: 36,
        alignment: Alignment.center,
        decoration: BoxDecoration(color: down ? look.hover : touchFill(look), borderRadius: BorderRadius.circular(10), border: recording ? Border.all(color: look.accent, width: 2) : null),
        child: Text(
          recording ? 'Type a shortcut' : (cur == null || cur.isEmpty ? 'None' : cur),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Look.font(recording || cur == null || cur.isEmpty ? 14 : 15, recording || cur == null || cur.isEmpty ? look.textDim : look.text, bold: custom && !recording),
        ),
      ),
    );
    final def = c['default'] as String?;
    final slot = SizedBox(
      width: 64,
      child: recording
          ? DButton(fill: touchFill(look), onTap: () => act('clear'), child: const Text('Clear'))
          : custom
              ? Tooltip(
                  message: 'Restore Default (${def ?? 'none'})',
                  child: _Press(
                    onTap: () => act('reset'),
                    builder: (down) => Container(
                      width: 44,
                      height: 44,
                      decoration: BoxDecoration(color: down ? look.hover : null, shape: BoxShape.circle),
                      child: Center(child: DesktopIcon(DIcon.undo, size: 20, color: look.textDim)),
                    ),
                  ),
                )
              : null,
    );
    return LayoutBuilder(builder: (context, bc) {
      final label = Text(c['label'] as String, maxLines: 2, overflow: TextOverflow.ellipsis, style: Look.font(15, look.text));
      if (bc.maxWidth >= 150 + 64 + 120) {
        return ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 52),
          child: Row(children: [Expanded(child: label), const SizedBox(width: 8), field, Align(alignment: Alignment.centerRight, child: slot)]),
        );
      }
      // (narrow: the name over its field)
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          label,
          const SizedBox(height: 6),
          Row(children: [field, const Spacer(), slot]),
        ]),
      );
    });
  }
}

/// The conflict prompt under a row: what the combination runs into and Swap / Replace / Use
/// Anyway / Cancel (kn_ui::keys row's).
class _Prompt extends StatelessWidget {
  const _Prompt({required this.p, required this.act});
  final Map<String, dynamic> p;
  final void Function(String op) act;
  @override
  Widget build(BuildContext context) {
    final look = LookScope.of(context);
    final refused = p['refused'] as String?;
    final taken = p['taken'] == true;
    final swap = p['swap'] as String?;
    return Container(
      margin: const EdgeInsets.only(bottom: 10, top: 2),
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(color: touchFill(look), borderRadius: BorderRadius.circular(12), border: Border.all(color: look.accent)),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
        if (refused != null) Text(refused, style: Look.font(15, look.text)),
        for (final l in (p['lines'] as List? ?? const [])) Text(l as String, style: Look.font(15, look.text)),
        for (final w in (p['warnings'] as List? ?? const [])) Padding(padding: const EdgeInsets.only(top: 2), child: Text(w as String, style: Look.font(13.5, look.textDim))),
        const SizedBox(height: 10),
        Wrap(spacing: 8, runSpacing: 8, children: [
          if (refused == null && taken && swap != null) Tooltip(message: swap, child: DButton(fill: touchCard(look), onTap: () => act('swap'), child: const Text('Swap'))),
          if (refused == null && taken) DButton(fill: touchCard(look), onTap: () => act('replace'), child: const Text('Replace')),
          if (refused == null && !taken) DButton(fill: touchCard(look), onTap: () => act('use'), child: const Text('Use Anyway')),
          DButton(fill: touchCard(look), onTap: () => act('cancel'), child: Text(refused == null ? 'Cancel' : 'OK')),
        ]),
      ]),
    );
  }
}

/// A pressable area, dimmed while a finger is on it.
class _Press extends StatefulWidget {
  const _Press({required this.onTap, required this.builder});
  final VoidCallback onTap;
  final Widget Function(bool down) builder;
  @override
  State<_Press> createState() => _PressState();
}

class _PressState extends State<_Press> {
  bool _down = false;
  @override
  Widget build(BuildContext context) => GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: (_) => setState(() => _down = true),
        onTapCancel: () => setState(() => _down = false),
        onTapUp: (_) {
          setState(() => _down = false);
          widget.onTap();
        },
        child: widget.builder(_down),
      );
}

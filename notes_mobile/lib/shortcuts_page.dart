// Settings > Keyboard Shortcuts, as the desktop's Settings > Shortcuts (kn-ui keys.rs `page`),
// for a hardware keyboard, in Notes' sheet look: the menu commands keys.dart carries out, by
// menu, searchable, with their shortcuts; tap one and press keys to give it another (Ctrl,
// Shift, Alt or Meta pressed on its own waits for the key it goes with; Esc cancels), Clear for
// none, Restore Default for one or Restore Defaults for all. A combination another command has
// asks first (Swap / Replace / Cancel), as do the system's habits (Use Anyway / Cancel); keys
// that would break typing are refused. Saved in settings.json as the desktop's key: lines.
import 'package:flutter/cupertino.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'shortcuts.dart';
import 'state.dart';
import 'theme.dart';
import 'ui/bramble_icon.dart';
import 'ui/glass.dart';
import 'ui/sheet.dart';

Future<void> showShortcuts(BuildContext context, AppState s) => showSheet<void>(
  context,
  title: 'Keyboard Shortcuts',
  builder: (ctx) => ShortcutsPage(state: s),
);

/// The note under the search field.
const shortcutsNote = 'Tap a shortcut, then press the new keys on a keyboard (Esc cancels).';

class ShortcutsPage extends StatefulWidget {
  const ShortcutsPage({super.key, required this.state});
  final AppState state;
  @override
  State<ShortcutsPage> createState() => _ShortcutsPageState();
}

class _ShortcutsPageState extends State<ShortcutsPage> {
  final _query = TextEditingController();
  final _keys = FocusNode(debugLabel: 'shortcut field');

  /// The command whose field waits for keys.
  String? _recording;

  /// A combination waiting on the conflict prompt.
  Pending? _pending;

  /// Menus opened on the page (kept while the app runs, as the desktop keeps them).
  static final _open = <String>{};

  Settings get _st => widget.state.settings;
  Bindings get _b => _st.bindings;

  @override
  void dispose() {
    recordingShortcut = false;
    _query.dispose();
    _keys.dispose();
    super.dispose();
  }

  /// The bindings changed: saved with the settings.
  void _commit() {
    _st.bindings = _b;
    _st.save();
    widget.state.changed();
  }

  void _record(String? name) {
    recordingShortcut = name != null;
    setState(() {
      _recording = name;
      _pending = null;
    });
    if (name != null) {
      _keys.requestFocus();
    } else {
      _keys.unfocus();
    }
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    final hk = HardwareKeyboard.instance;
    final esc = e.logicalKey == LogicalKeyboardKey.escape && !hk.isControlPressed && !hk.isAltPressed && !hk.isShiftPressed && !hk.isMetaPressed;
    final name = _recording;
    if (name == null) {
      // (Esc answers the prompt with Cancel)
      if (_pending != null && esc && e is KeyDownEvent) {
        setState(() => _pending = null);
        _keys.unfocus();
        return KeyEventResult.handled;
      }
      return KeyEventResult.ignored;
    }
    if (e is KeyUpEvent) return KeyEventResult.handled;
    // (a modifier on its own: wait for the key it goes with)
    if (isModifierKey(e.logicalKey)) return KeyEventResult.handled;
    if (esc) {
      _record(null);
      return KeyEventResult.handled;
    }
    final t = chordOf(e);
    final c = t == null ? null : Chord.parse(t);
    if (c == null) return KeyEventResult.handled;
    recordingShortcut = false;
    final def = commandNamed(name)?.def;
    Pending? pending;
    if (_b.chord(name, def) != c) {
      final chk = check(c, name, _b);
      if (chk.isClear) {
        _b.set(name, c, def);
        _commit();
      } else {
        pending = (name, c, chk);
      }
    }
    setState(() {
      _recording = null;
      _pending = pending;
    });
    // (the prompt keeps the keys, for Esc)
    if (pending == null) _keys.unfocus();
    return KeyEventResult.handled;
  }

  void _answer(String op) {
    final p = _pending;
    if (p != null) {
      switch (op) {
        case 'swap':
          swapPending(p, _b);
        case 'replace' || 'use':
          replacePending(p, _b);
      }
      if (op != 'cancel') _commit();
    }
    setState(() => _pending = null);
    _keys.unfocus();
  }

  @override
  Widget build(BuildContext context) {
    final p = Palette.of(context);
    final b = _b;
    final changed = b.length;
    final q = _query.text.trim().toLowerCase();
    final menus = <String>[];
    for (final c in keyCommands) {
      if (!menus.contains(c.menu)) menus.add(c.menu);
    }
    bool matches(KeyCommand c) =>
        q.isEmpty || c.label.toLowerCase().contains(q) || c.menu.toLowerCase().contains(q) || (b.shortcut(c.name, c.def) ?? '').toLowerCase().contains(q);
    final out = <Widget>[
      // the search field and Restore Defaults (for all)
      Padding(
        padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
        child: Row(
          children: [
            Expanded(
              child: Container(
                height: 36,
                decoration: BoxDecoration(color: p.searchFill, borderRadius: BorderRadius.circular(18)),
                child: Row(
                  children: [
                    const SizedBox(width: 10),
                    suiteOrIcon(brambleSearch, 18, p.secondary),
                    const SizedBox(width: 6),
                    Expanded(
                      child: TextField(
                        controller: _query,
                        onChanged: (_) => setState(() {}),
                        style: Type.body(p.label),
                        cursorColor: p.accent,
                        autocorrect: false,
                        decoration: InputDecoration.collapsed(hintText: 'Search', hintStyle: Type.body(p.secondary)),
                      ),
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 8),
            _Button(
              label: 'Restore Defaults',
              onTap: changed == 0
                  ? null
                  : () {
                      b.resetAll();
                      _commit();
                      _record(null);
                    },
            ),
          ],
        ),
      ),
      Padding(
        padding: const EdgeInsets.fromLTRB(32, 0, 32, 14),
        child: Text(
          changed == 0 ? shortcutsNote : '$shortcutsNote $changed ${changed == 1 ? 'shortcut' : 'shortcuts'} changed.',
          style: Type.footnote(p.secondary),
        ),
      ),
    ];
    var shown = 0;
    for (final m in menus) {
      final rows = [
        for (final c in keyCommands)
          if (c.menu == m && matches(c)) c,
      ];
      if (rows.isEmpty) continue;
      shown += rows.length;
      final busy = rows.any((c) => c.name == _recording || _pending?.$1 == c.name);
      final open = q.isNotEmpty || busy || _open.contains(m);
      final custom = rows.where((c) => b.isCustom(c.name)).length;
      out.add(
        Card2(
          children: [
            _Header(title: m, open: open, custom: custom, onTap: q.isEmpty && !busy ? () => setState(() => open ? _open.remove(m) : _open.add(m)) : null),
            if (open)
              for (final c in rows)
                Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    _Row(
                      c: c,
                      shortcut: b.shortcut(c.name, c.def),
                      custom: b.isCustom(c.name),
                      recording: _recording == c.name,
                      onField: () => _record(_recording == c.name ? null : c.name),
                      onClear: () {
                        b.set(c.name, null, c.def);
                        _commit();
                        _record(null);
                      },
                      onReset: () {
                        b.reset(c.name);
                        _commit();
                        setState(() => _pending = null);
                      },
                    ),
                    if (_pending != null && _pending!.$1 == c.name) _Prompt(p: _pending!, b: b, answer: _answer),
                  ],
                ),
          ],
        ),
      );
    }
    if (shown == 0) {
      out.add(
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 32, vertical: 8),
          child: Text('No commands match “${_query.text.trim()}”.', style: Type.subhead(p.secondary)),
        ),
      );
    }
    // (the field waiting for keys takes the keyboard's presses)
    return Focus(
      focusNode: _keys,
      onKeyEvent: _key,
      child: ListView(padding: const EdgeInsets.only(top: 4, bottom: 24), children: out),
    );
  }
}

/// A text button in Notes' look (a filled capsule, the accent's text), 44 dp to tap.
class _Button extends StatelessWidget {
  const _Button({required this.label, required this.onTap});
  final String label;
  final VoidCallback? onTap;
  @override
  Widget build(BuildContext context) {
    final p = Palette.of(context);
    return Semantics(
      button: true,
      enabled: onTap != null,
      child: Pressable(
        onTap: onTap,
        child: ConstrainedBox(
          constraints: const BoxConstraints(minHeight: 44, minWidth: 44),
          child: Center(
            widthFactor: 1,
            // (as wide as its label: in a Wrap or a Column it would otherwise fill the width)
            child: Container(
              height: 36,
              padding: const EdgeInsets.symmetric(horizontal: 14),
              decoration: BoxDecoration(color: p.fill, borderRadius: BorderRadius.circular(18)),
              child: Center(
                widthFactor: 1,
                child: Text(label, maxLines: 1, style: Type.text(15, onTap == null ? p.tertiary : p.accent, weight: FontWeight.w500)),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// A menu's header: its name, how many are custom, ⌄ open or › shut.
class _Header extends StatelessWidget {
  const _Header({required this.title, required this.open, required this.custom, this.onTap});
  final String title;
  final bool open;
  final int custom;
  final VoidCallback? onTap;
  @override
  Widget build(BuildContext context) {
    final p = Palette.of(context);
    return Semantics(
      button: onTap != null,
      expanded: open,
      child: Pressable(
        onTap: onTap,
        child: SizedBox(
          height: 48,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16),
            child: Row(
              children: [
                Expanded(
                  child: Text(title, maxLines: 1, overflow: TextOverflow.ellipsis, style: Type.title(p.label)),
                ),
                if (custom > 0)
                  Padding(
                    padding: const EdgeInsets.only(right: 10),
                    child: Text('$custom changed', style: Type.footnote(p.secondary)),
                  ),
                Icon(open ? CupertinoIcons.chevron_down : CupertinoIcons.chevron_right, size: 16, color: p.tertiary),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// One command: its name, its shortcut field, and Restore Default when it has a custom one
/// (Clear while the field waits for keys). On a narrow screen the field goes under the name.
class _Row extends StatelessWidget {
  const _Row({
    required this.c,
    required this.shortcut,
    required this.custom,
    required this.recording,
    required this.onField,
    required this.onClear,
    required this.onReset,
  });
  final KeyCommand c;
  final String? shortcut;
  final bool custom, recording;
  final VoidCallback onField, onClear, onReset;

  static const _fieldWidth = 150.0, _slot = 76.0, _minLabel = 110.0;

  @override
  Widget build(BuildContext context) {
    final p = Palette.of(context);
    final none = shortcut == null || shortcut!.isEmpty;
    final field = Semantics(
      button: true,
      label: 'Shortcut: ${none ? 'None' : shortcut}',
      child: Pressable(
        onTap: onField,
        child: SizedBox(
          width: _fieldWidth,
          height: 44,
          child: Center(
            child: Container(
              height: 36,
              alignment: Alignment.center,
              padding: const EdgeInsets.symmetric(horizontal: 8),
              decoration: BoxDecoration(
                color: p.fill,
                borderRadius: BorderRadius.circular(10),
                border: Border.all(color: recording ? p.accent : Colors.transparent, width: 2),
              ),
              child: Text(
                recording ? 'Type a shortcut' : (none ? 'None' : shortcut!),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: Type.text(
                  recording || none ? 14 : 15,
                  recording || none ? p.secondary : p.label,
                  weight: custom && !recording ? FontWeight.w600 : FontWeight.w400,
                ),
              ),
            ),
          ),
        ),
      ),
    );
    final def = c.def == null ? 'none' : (normalizeChord(c.def!) ?? c.def!);
    final slot = SizedBox(
      width: _slot,
      child: recording
          ? Align(
              alignment: Alignment.centerRight,
              child: _Button(label: 'Clear', onTap: onClear),
            )
          : custom
          ? Align(
              alignment: Alignment.centerRight,
              child: Tooltip(
                message: 'Restore Default ($def)',
                child: Semantics(
                  button: true,
                  label: 'Restore Default ($def)',
                  child: Pressable(
                    onTap: onReset,
                    child: SizedBox.square(dimension: 44, child: Icon(CupertinoIcons.arrow_uturn_left, size: 20, color: p.secondary)),
                  ),
                ),
              ),
            )
          : null,
    );
    return LayoutBuilder(
      builder: (context, box) {
        final label = Text(c.label, maxLines: 2, overflow: TextOverflow.ellipsis, style: Type.body(p.label));
        if (box.maxWidth - 24 >= _fieldWidth + _slot + _minLabel) {
          return ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 52),
            child: Padding(
              padding: const EdgeInsets.only(left: 16, right: 8),
              child: Row(
                children: [
                  Expanded(child: label),
                  const SizedBox(width: 8),
                  field,
                  slot,
                ],
              ),
            ),
          );
        }
        // (narrow: the name over its field)
        return Padding(
          padding: const EdgeInsets.fromLTRB(16, 10, 8, 4),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              label,
              Row(children: [field, const Spacer(), slot]),
            ],
          ),
        );
      },
    );
  }
}

/// The conflict prompt under a row: what the combination runs into and Swap / Replace / Use
/// Anyway / Cancel (kn_ui::keys row's); a refused one only says why, with OK.
class _Prompt extends StatelessWidget {
  const _Prompt({required this.p, required this.b, required this.answer});
  final Pending p;
  final Bindings b;
  final void Function(String op) answer;
  @override
  Widget build(BuildContext context) {
    final pal = Palette.of(context);
    final (_, chord, chk) = p;
    final t = chord.text;
    final refused = chk.refused;
    final taken = chk.taken.isNotEmpty;
    final swap = swapText(p, b);
    return Container(
      margin: const EdgeInsets.fromLTRB(16, 2, 16, 12),
      padding: const EdgeInsets.fromLTRB(12, 12, 12, 8),
      decoration: BoxDecoration(
        color: pal.fill,
        borderRadius: BorderRadius.circular(12),
        border: Border.all(color: pal.accent),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          if (refused != null) Text(refused, style: Type.subhead(pal.label)),
          if (refused == null) ...[
            for (final n in chk.taken) Text('$t is already the shortcut for ${fullName(n)}.', style: Type.subhead(pal.label)),
            for (final f in chk.fixed) Text('$t also $f.', style: Type.subhead(pal.label)),
            for (final w in chk.warnings)
              Padding(
                padding: const EdgeInsets.only(top: 2),
                child: Text(w, style: Type.footnote(pal.secondary)),
              ),
          ],
          const SizedBox(height: 4),
          Wrap(
            spacing: 8,
            children: [
              if (refused == null && taken && swap != null)
                Tooltip(
                  message: swap,
                  child: _Button(label: 'Swap', onTap: () => answer('swap')),
                ),
              if (refused == null && taken)
                Tooltip(
                  message: chk.taken.length == 1 ? '${fullName(chk.taken.single)} is left without a shortcut' : 'They are left without a shortcut',
                  child: _Button(label: 'Replace', onTap: () => answer('replace')),
                ),
              if (refused == null && !taken) _Button(label: 'Use Anyway', onTap: () => answer('use')),
              _Button(label: refused == null ? 'Cancel' : 'OK', onTap: () => answer('cancel')),
            ],
          ),
        ],
      ),
    );
  }
}

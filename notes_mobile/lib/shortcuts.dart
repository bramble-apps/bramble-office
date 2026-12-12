// A hardware keyboard's shortcuts, as the desktop's Settings > Shortcuts keeps them (kn-ui
// keys.rs, ported): the menu commands keys.dart carries out, named and grouped as the desktop
// Notes' menus name them (nt-app data/menus.txt; items of the qualified submenus as "Find >
// Find…"), each with its default; the custom ones (Bindings) saved in settings.json as the
// desktop's `key:<command>=<shortcut or none>` lines; a press as the menus write it
// ("Ctrl+Shift+K"); and what a new combination would run into (refused / check), for the page
// (shortcuts_page.dart).
import 'package:flutter/services.dart';

/// One command the page lists.
class KeyCommand {
  const KeyCommand(this.menu, this.name, this.def, {String? label}) : label = label ?? name;

  /// Its menu in the desktop's menu bar (the page's groups, in the order they come).
  final String menu;

  /// The name it is run and saved by (unique).
  final String name;

  /// What the page shows ("Find > Find…").
  final String label;

  /// Its default shortcut (menus.txt's ⌘ as Ctrl, ⌥ as Alt, ⇧ as Shift).
  final String? def;
}

/// The commands keys.dart carries out, by menu as the desktop Notes has them.
const keyCommands = <KeyCommand>[
  KeyCommand('File', 'New Note', 'Ctrl+N'),
  KeyCommand('File', 'New Folder', 'Ctrl+Shift+N'),
  KeyCommand('File', 'Duplicate Note', 'Ctrl+D'),
  KeyCommand('File', 'Print…', 'Ctrl+P'),
  KeyCommand('Edit', 'Undo Typing', 'Ctrl+Z'),
  KeyCommand('Edit', 'Redo', 'Ctrl+Shift+Z'),
  KeyCommand('Edit', 'Select All', 'Ctrl+A'),
  KeyCommand('Edit', 'Add Link…', 'Ctrl+K'),
  KeyCommand('Edit', 'Find > Note List Search…', 'Ctrl+Alt+F'),
  KeyCommand('Edit', 'Find > Find…', 'Ctrl+F'),
  KeyCommand('Format', 'Title', 'Ctrl+Shift+T'),
  KeyCommand('Format', 'Heading', 'Ctrl+Shift+H'),
  KeyCommand('Format', 'Subheading', 'Ctrl+Shift+J'),
  KeyCommand('Format', 'Body', 'Ctrl+Shift+B'),
  KeyCommand('Format', 'Bulleted List', 'Ctrl+Shift+7'),
  KeyCommand('Format', 'Dashed List', 'Ctrl+Shift+8'),
  KeyCommand('Format', 'Numbered List', 'Ctrl+Shift+9'),
  KeyCommand('Format', 'Checklist', 'Ctrl+Shift+L'),
  KeyCommand('View', 'as List', 'Ctrl+1'),
  KeyCommand('View', 'as Gallery', 'Ctrl+2'),
  KeyCommand('View', 'Show Attachments Browser', 'Ctrl+3'),
  KeyCommand('View', 'Zoom In', 'Ctrl+Shift+.'),
  KeyCommand('View', 'Zoom Out', 'Ctrl+Shift+,'),
  KeyCommand('View', 'Actual Size', 'Ctrl+Shift+0'),
];

/// A key the app uses outside its menus (kn_ui::keys Fixed).
typedef FixedKey = (String chord, String what);

/// The keys every text field uses with Ctrl (kn_ui::keys text_keys): for the conflicts.
const textKeys = <FixedKey>[
  ('Ctrl+Left', 'goes to the previous word in text'),
  ('Ctrl+Right', 'goes to the next word in text'),
  ('Ctrl+Shift+Left', 'selects to the previous word in text'),
  ('Ctrl+Shift+Right', 'selects to the next word in text'),
  ('Ctrl+Home', 'goes to the start of the text'),
  ('Ctrl+End', 'goes to the end of the text'),
  ('Ctrl+Backspace', 'deletes a word in text'),
  ('Ctrl+Delete', 'deletes a word in text'),
];

/// Names keys.rs reads besides its own ("Escape" for "Esc"…).
const _aliases = {
  'Escape': 'Esc',
  'ArrowLeft': 'Left',
  'ArrowRight': 'Right',
  'ArrowUp': 'Up',
  'ArrowDown': 'Down',
  'Return': 'Enter',
  'Del': 'Delete',
  'Ins': 'Insert',
};

/// Named keys (not characters) a chord can have.
final _named = <String>{
  'Left',
  'Right',
  'Up',
  'Down',
  'Enter',
  'Esc',
  'Tab',
  'Backspace',
  'Delete',
  'Insert',
  'Home',
  'End',
  'PageUp',
  'PageDown',
  'Space',
  for (var i = 1; i <= 35; i++) 'F$i',
};

/// A key with its modifiers, as the menus write it ("Ctrl+Shift+Z"; kn_ui::keys Chord).
class Chord {
  factory Chord(bool ctrl, bool alt, bool shift, String key) {
    // (Shift+[ arrives as "{"; the menus write it Shift+[; keys that take Shift on most layouts
    // are the same key with or without it)
    switch (key) {
      case '{':
        return Chord._(ctrl, alt, true, '[');
      case '}':
        return Chord._(ctrl, alt, true, ']');
      case '+' || ':' || '|' || '?' || '!':
        return Chord._(ctrl, alt, false, key);
    }
    return Chord._(ctrl, alt, shift, key);
  }
  const Chord._(this.ctrl, this.alt, this.shift, this.key);
  final bool ctrl, alt, shift;

  /// The key's name as the menus write it ("K", "7", ".", "F5", "Left", "Esc").
  final String key;

  /// "Ctrl+Shift+Z" (also "Ctrl++", "Ctrl+{"); null for Super (the desktop keeps those) or a
  /// key it doesn't know.
  static Chord? parse(String s) {
    var ctrl = false, alt = false, shift = false;
    String? key;
    for (final p in s.split('+').where((p) => p.isNotEmpty)) {
      switch (p) {
        case 'Ctrl':
          ctrl = true;
        case 'Alt':
          alt = true;
        case 'Shift':
          shift = true;
        case 'Super':
          return null;
        default:
          key = p;
      }
    }
    // ("Ctrl++" splits into an empty last part)
    var k = key ?? (s.endsWith('+') ? '+' : '');
    if (k.isEmpty) return null;
    k = _aliases[k] ?? k;
    if (k.runes.length == 1) {
      k = k.toUpperCase();
    } else if (!_named.contains(k)) {
      return null;
    }
    return Chord(ctrl, alt, shift, k);
  }

  String get text => [if (ctrl) 'Ctrl', if (alt) 'Alt', if (shift) 'Shift', key].join('+');

  bool get bare => !ctrl && !alt;

  @override
  bool operator ==(Object other) => other is Chord && other.ctrl == ctrl && other.alt == alt && other.shift == shift && other.key == key;
  @override
  int get hashCode => Object.hash(ctrl, alt, shift, key);
  @override
  String toString() => text;
}

/// The shortcut text in the menus' form ("Ctrl+{" -> "Ctrl+Shift+["); null when it can't be read.
String? normalizeChord(String s) => Chord.parse(s)?.text;

/// The custom shortcuts: command name -> shortcut ("" for none). Commands not in it keep their
/// default (kn_ui::keys Bindings).
class Bindings {
  Bindings([Map<String, String>? m]) : _m = {...?m};
  final Map<String, String> _m;

  /// Read from settings.json's `key:` lines (as the desktop's settings file has them).
  factory Bindings.fromText(String text) {
    final b = Bindings();
    for (final line in text.split('\n')) {
      final at = line.indexOf('=');
      if (at < 0) continue;
      b.read(line.substring(0, at).trim(), line.substring(at + 1).trim());
    }
    return b;
  }

  Bindings copy() => Bindings(_m);

  /// The command's shortcut now (its custom one, else its default).
  String? shortcut(String cmd, String? def) {
    final s = _m[cmd];
    if (s != null) return s.isEmpty ? null : s;
    return def == null ? null : (normalizeChord(def) ?? def);
  }

  Chord? chord(String cmd, String? def) {
    final s = shortcut(cmd, def);
    return s == null ? null : Chord.parse(s);
  }

  /// Give `cmd` this chord (null: no shortcut); its default again drops the custom entry.
  void set(String cmd, Chord? chord, String? def) {
    final d = def == null ? null : Chord.parse(def);
    if (chord == d && (chord != null || def == null)) {
      _m.remove(cmd);
    } else {
      _m[cmd] = chord?.text ?? '';
    }
  }

  void reset(String cmd) => _m.remove(cmd);
  void resetAll() => _m.clear();
  bool isCustom(String cmd) => _m.containsKey(cmd);

  /// How many commands have a custom shortcut.
  int get length => _m.length;
  bool get isEmpty => _m.isEmpty;

  /// Lines for the settings: `key:<command>=<shortcut or none>` ('=' and '%' in a name written
  /// %3D / %25), by name as the desktop writes them.
  String toText() {
    final names = _m.keys.toList()..sort();
    return names.map((k) => 'key:${k.replaceAll('%', '%25').replaceAll('=', '%3D')}=${_m[k]!.isEmpty ? 'none' : _m[k]}\n').join();
  }

  /// Takes a settings line's key and value if it is one of [toText]'s.
  bool read(String k, String v) {
    if (!k.startsWith('key:')) return false;
    final name = k.substring(4).replaceAll('%3D', '=').replaceAll('%25', '%');
    if (v == 'none') {
      _m[name] = '';
    } else {
      final s = normalizeChord(v);
      if (s != null) _m[name] = s;
    }
    return true;
  }

  @override
  bool operator ==(Object other) => other is Bindings && other._m.length == _m.length && _m.entries.every((e) => other._m[e.key] == e.value);
  @override
  int get hashCode => Object.hashAllUnordered(_m.entries.map((e) => Object.hash(e.key, e.value)));
}

/// The command among `commands` that has `chord` now (its custom shortcut, else its default).
String? commandFor(String chord, Bindings b, [List<KeyCommand> commands = keyCommands]) {
  final c = Chord.parse(chord);
  if (c == null) return null;
  for (final k in commands) {
    if (b.chord(k.name, k.def) == c) return k.name;
  }
  return null;
}

KeyCommand? commandNamed(String name, [List<KeyCommand> commands = keyCommands]) {
  for (final k in commands) {
    if (k.name == name) return k;
  }
  return null;
}

/// What `name` is called on the page ("Edit > Find > Find…").
String fullName(String name, [List<KeyCommand> commands = keyCommands]) {
  final k = commandNamed(name, commands);
  return k == null ? name : '${k.menu} > ${k.label}';
}

/// What a new combination would run into.
class Check {
  /// It can't be used at all (why).
  String? refused;

  /// Commands that have it now.
  final taken = <String>[];

  /// The app's own keys that use it (what they do).
  final fixed = <String>[];

  /// The desktop's or every app's habits it goes against.
  final warnings = <String>[];

  bool get isClear => refused == null && taken.isEmpty && fixed.isEmpty && warnings.isEmpty;
}

/// Combinations the desktop takes before any app sees them.
const _desktopTakes = [
  ('Alt+F4', 'the desktop closes the window with it'),
  ('Alt+Tab', 'the desktop switches windows with it'),
  ('Alt+Shift+Tab', 'the desktop switches windows with it'),
  ('Ctrl+Alt+Delete', 'the system keeps it'),
  ('Ctrl+Alt+Backspace', 'the system keeps it'),
];

/// Combinations many desktops use: they may never reach the app.
const _desktopUses = [
  ('Ctrl+Alt+Left', 'switches workspaces on many desktops'),
  ('Ctrl+Alt+Right', 'switches workspaces on many desktops'),
  ('Ctrl+Alt+Up', 'switches workspaces on many desktops'),
  ('Ctrl+Alt+Down', 'switches workspaces on many desktops'),
  ('Ctrl+Alt+T', 'opens a terminal on many desktops'),
  ('Ctrl+Alt+L', 'locks the screen on many desktops'),
  ('Ctrl+Alt+D', 'shows the desktop on many desktops'),
  ('Alt+Space', 'opens the window menu on many desktops'),
  ('Alt+F1', 'opens the desktop\'s launcher on many desktops'),
  ('Alt+F2', 'opens the desktop\'s run dialog on many desktops'),
  ('Alt+F7', 'moves the window on many desktops'),
  ('Alt+F8', 'resizes the window on many desktops'),
  ('Alt+F10', 'maximizes the window on many desktops'),
];

/// What these do in nearly every app (and still do in text fields here).
const _habits = [
  ('Ctrl+Q', 'Quit'),
  ('Ctrl+W', 'Close'),
  ('Ctrl+S', 'Save'),
  ('Ctrl+Z', 'Undo'),
  ('Ctrl+Shift+Z', 'Redo'),
  ('Ctrl+Y', 'Redo'),
  ('Ctrl+X', 'Cut'),
  ('Ctrl+C', 'Copy'),
  ('Ctrl+V', 'Paste'),
  ('Ctrl+A', 'Select All'),
];

/// Pairs that do the same thing: Ctrl+Y redoes as Ctrl+Shift+Z does.
const _same = [('Ctrl+Y', 'Ctrl+Shift+Z')];

const _moves = {'Enter', 'Tab', 'Backspace', 'Delete', 'Left', 'Right', 'Up', 'Down', 'Home', 'End', 'PageUp', 'PageDown'};

/// Why a combination can never be a shortcut, if it can't.
String? refused(Chord c) {
  final t = c.text;
  if (c.bare) {
    if (c.key == 'Esc') return 'Esc cancels: it can\'t be a shortcut on its own.';
    // (letters, digits, punctuation and Space type something)
    if (c.key.runes.length == 1 || c.key == 'Space') return '$t on its own would run the command instead of typing: add Ctrl or Alt.';
    if (_moves.contains(c.key)) return '$t moves or edits in text and tables: add Ctrl or Alt.';
  }
  for (final (s, why) in _desktopTakes) {
    if (Chord.parse(s) == c) return '$t can\'t be used: $why.';
  }
  return null;
}

/// What giving `cmd` the combination `c` would run into, with the bindings `b`.
Check check(Chord c, String cmd, Bindings b, {List<KeyCommand> commands = keyCommands, List<FixedKey> fixed = textKeys}) {
  final out = Check()..refused = refused(c);
  if (out.refused != null) return out;
  final t = c.text;
  for (final k in commands) {
    if (k.name != cmd && b.chord(k.name, k.def) == c) out.taken.add(k.name);
  }
  for (final (chord, what) in fixed) {
    if (Chord.parse(chord) == c) out.fixed.add(what);
  }
  for (final (s, why) in _desktopUses) {
    if (Chord.parse(s) == c) out.warnings.add('$t $why; it may never reach the app.');
  }
  // (none for the command that has it by default: Undo on Ctrl+Z)
  final d = commandNamed(cmd, commands)?.def;
  final own = d == null ? null : Chord.parse(d);
  bool same(Chord a) =>
      own == a ||
      _same.any((p) {
        final pair = [Chord.parse(p.$1), Chord.parse(p.$2)];
        return pair.contains(a) && own != null && pair.contains(own);
      });
  if (!same(c)) {
    for (final (s, role) in _habits) {
      if (Chord.parse(s) == c) {
        out.warnings.add('$t is $role in nearly every app, and stays $role in text fields here.');
        break;
      }
    }
    for (final (a, b2) in _same) {
      if (Chord.parse(a) == c) out.warnings.add('$t also redoes (as $b2 does) while editing text and on the canvas.');
    }
  }
  return out;
}

/// A combination waiting on the conflict prompt: the command, the chord, what it runs into.
typedef Pending = (String cmd, Chord chord, Check check);

/// Swap: the other command (the one that has it) takes `cmd`'s old shortcut, `cmd` the new one;
/// false when there isn't exactly one other or `cmd` has no shortcut to give.
bool swapPending(Pending p, Bindings b, [List<KeyCommand> commands = keyCommands]) {
  final (cmd, chord, chk) = p;
  final def = commandNamed(cmd, commands)?.def;
  final old = b.chord(cmd, def);
  if (chk.refused != null || old == null || chk.taken.length != 1) return false;
  final other = chk.taken.single;
  b.set(other, old, commandNamed(other, commands)?.def);
  b.set(cmd, chord, def);
  return true;
}

/// Replace: the commands that have it are left without one, `cmd` takes it. (Also Use Anyway,
/// when nothing has it.)
void replacePending(Pending p, Bindings b, [List<KeyCommand> commands = keyCommands]) {
  final (cmd, chord, chk) = p;
  if (chk.refused != null) return;
  for (final o in chk.taken) {
    b.set(o, null, commandNamed(o, commands)?.def);
  }
  b.set(cmd, chord, commandNamed(cmd, commands)?.def);
}

/// What Swap would do, for its tooltip ("Edit > Find > Find… gets Ctrl+K"); null when it can't.
String? swapText(Pending p, Bindings b, [List<KeyCommand> commands = keyCommands]) {
  final (cmd, _, chk) = p;
  final old = b.chord(cmd, commandNamed(cmd, commands)?.def);
  if (old == null || chk.taken.length != 1) return null;
  return '${fullName(chk.taken.single, commands)} gets ${old.text}';
}

// ---- hardware key presses

/// The names the menus give keys that aren't characters (kn_ui::keys Chord::parse's).
final Map<LogicalKeyboardKey, String> _keyNames = {
  LogicalKeyboardKey.arrowLeft: 'Left',
  LogicalKeyboardKey.arrowRight: 'Right',
  LogicalKeyboardKey.arrowUp: 'Up',
  LogicalKeyboardKey.arrowDown: 'Down',
  LogicalKeyboardKey.enter: 'Enter',
  LogicalKeyboardKey.numpadEnter: 'Enter',
  LogicalKeyboardKey.escape: 'Esc',
  LogicalKeyboardKey.tab: 'Tab',
  LogicalKeyboardKey.backspace: 'Backspace',
  LogicalKeyboardKey.delete: 'Delete',
  LogicalKeyboardKey.home: 'Home',
  LogicalKeyboardKey.end: 'End',
  LogicalKeyboardKey.pageUp: 'PageUp',
  LogicalKeyboardKey.pageDown: 'PageDown',
  LogicalKeyboardKey.space: 'Space',
  LogicalKeyboardKey.insert: 'Insert',
  for (final (i, k) in [
    LogicalKeyboardKey.f1,
    LogicalKeyboardKey.f2,
    LogicalKeyboardKey.f3,
    LogicalKeyboardKey.f4,
    LogicalKeyboardKey.f5,
    LogicalKeyboardKey.f6,
    LogicalKeyboardKey.f7,
    LogicalKeyboardKey.f8,
    LogicalKeyboardKey.f9,
    LogicalKeyboardKey.f10,
    LogicalKeyboardKey.f11,
    LogicalKeyboardKey.f12,
    LogicalKeyboardKey.f13,
    LogicalKeyboardKey.f14,
    LogicalKeyboardKey.f15,
    LogicalKeyboardKey.f16,
    LogicalKeyboardKey.f17,
    LogicalKeyboardKey.f18,
    LogicalKeyboardKey.f19,
    LogicalKeyboardKey.f20,
  ].indexed)
    k: 'F${i + 1}',
};

/// Keys read by where they are, not by the character they type with Shift (Shift+7 types "&"
/// but is the menus' Shift+7; Shift+. is Zoom In's).
final _byPlace = <PhysicalKeyboardKey, String>{
  PhysicalKeyboardKey.digit0: '0',
  PhysicalKeyboardKey.digit1: '1',
  PhysicalKeyboardKey.digit2: '2',
  PhysicalKeyboardKey.digit3: '3',
  PhysicalKeyboardKey.digit4: '4',
  PhysicalKeyboardKey.digit5: '5',
  PhysicalKeyboardKey.digit6: '6',
  PhysicalKeyboardKey.digit7: '7',
  PhysicalKeyboardKey.digit8: '8',
  PhysicalKeyboardKey.digit9: '9',
  PhysicalKeyboardKey.period: '.',
  PhysicalKeyboardKey.comma: ',',
};

final _modifiers = <LogicalKeyboardKey>{
  LogicalKeyboardKey.shiftLeft,
  LogicalKeyboardKey.shiftRight,
  LogicalKeyboardKey.controlLeft,
  LogicalKeyboardKey.controlRight,
  LogicalKeyboardKey.altLeft,
  LogicalKeyboardKey.altRight,
  LogicalKeyboardKey.metaLeft,
  LogicalKeyboardKey.metaRight,
  LogicalKeyboardKey.capsLock,
  LogicalKeyboardKey.numLock,
  LogicalKeyboardKey.scrollLock,
  LogicalKeyboardKey.fn,
  LogicalKeyboardKey.shift,
  LogicalKeyboardKey.control,
  LogicalKeyboardKey.alt,
  LogicalKeyboardKey.meta,
  LogicalKeyboardKey.altGraph,
};

/// Ctrl, Shift, Alt, Meta and the lock keys on their own: never a shortcut by themselves.
bool isModifierKey(LogicalKeyboardKey k) => _modifiers.contains(k);

/// A key press as the menus write it ("Ctrl+Alt+K", "Alt+/", "F5", "Ctrl+Shift+7"; Meta counts
/// as Ctrl); null for a modifier on its own or a key with no name.
String? chordOf(KeyEvent e) {
  final k = e.logicalKey;
  if (isModifierKey(k)) return null;
  var name = _byPlace[e.physicalKey] ?? _keyNames[k];
  if (name == null) {
    final label = k.keyLabel;
    if (label.isEmpty || label.runes.length != 1) return null;
    name = label.toUpperCase();
  }
  final hk = HardwareKeyboard.instance;
  return Chord(hk.isControlPressed || hk.isMetaPressed, hk.isAltPressed, hk.isShiftPressed, name).text;
}

/// Whether a press could be a shortcut at all (with Ctrl, Alt or Meta, or a function key).
bool maybeShortcut(KeyEvent e) {
  final hk = HardwareKeyboard.instance;
  if (hk.isControlPressed || hk.isMetaPressed || hk.isAltPressed) return true;
  final n = _keyNames[e.logicalKey];
  return n != null && n.startsWith('F') && n.length > 1;
}

/// A shortcut field is waiting for keys: keys.dart leaves the presses to it.
bool recordingShortcut = false;

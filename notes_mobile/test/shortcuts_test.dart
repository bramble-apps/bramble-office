// Settings > Keyboard Shortcuts (shortcuts.dart, kn-ui keys.rs ported): chords, what's refused
// or warned about, the saved key: lines, Swap / Replace, keys.dart running a custom shortcut,
// and the page on a phone-wide screen.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:notes/engine.dart';
import 'package:notes/keys.dart';
import 'package:notes/shortcuts.dart';
import 'package:notes/shortcuts_page.dart';
import 'package:notes/state.dart';
import 'package:notes/theme.dart';

class _NoEngine implements Engine {
  @override
  dynamic noSuchMethod(Invocation i) => null;
}

Chord c(String s) => Chord.parse(s)!;

void main() {
  test('chords read and write as the menus do', () {
    for (final s in [
      'Ctrl+Shift+Z',
      'Ctrl+Alt+N',
      'Ctrl++',
      'Ctrl+-',
      'Ctrl+=',
      'Alt+Enter',
      'F2',
      'Ctrl+Shift+[',
      'Ctrl+,',
      'Ctrl+Left',
      'Ctrl+Space',
      'Ctrl+Shift+.',
      'Alt+/',
    ]) {
      expect(c(s).text, s);
    }
    expect(c('Ctrl+{'), c('Ctrl+Shift+['));
    expect(c('Ctrl+Shift++'), c('Ctrl++'));
    expect(c('Shift+Ctrl+k').text, 'Ctrl+Shift+K');
    expect(c('Escape').text, 'Esc');
    expect(Chord.parse('Ctrl+Super+F'), isNull);
    // ("Ctrl+" is Ctrl and the + key, as keys.rs reads it)
    expect(Chord.parse('Ctrl+'), c('Ctrl++'));
    expect(Chord.parse('Ctrl+Nonsense'), isNull);
    expect(normalizeChord('Alt+Ctrl+f'), 'Ctrl+Alt+F');
  });

  test('every default is in the menus\' form, once', () {
    final seen = <Chord>{};
    final names = <String>{};
    for (final k in keyCommands) {
      expect(normalizeChord(k.def!), k.def, reason: k.name);
      expect(seen.add(c(k.def!)), isTrue, reason: k.def);
      expect(names.add(k.name), isTrue);
    }
    expect(keyCommands.map((k) => k.menu).toSet().toList(), ['File', 'Edit', 'Format', 'View']);
    expect(fullName('Find > Find…'), 'Edit > Find > Find…');
  });

  test('refuses typing, moving and the desktop\'s keys', () {
    for (final s in [
      'K',
      'Shift+K',
      '5',
      'Space',
      'Shift+/',
      'Enter',
      'Tab',
      'Shift+Left',
      'Backspace',
      'Delete',
      'Home',
      'PageDown',
      'Esc',
      'Alt+F4',
      'Alt+Tab',
      'Ctrl+Alt+Delete',
    ]) {
      expect(refused(c(s)), isNotNull, reason: s);
    }
    for (final s in ['F5', 'Shift+F3', 'Ctrl+K', 'Alt+K', 'Ctrl+Enter', 'Alt+Left', 'Ctrl+Delete']) {
      expect(refused(c(s)), isNull, reason: s);
    }
    expect(refused(c('Esc')), 'Esc cancels: it can\'t be a shortcut on its own.');
    expect(refused(c('K')), 'K on its own would run the command instead of typing: add Ctrl or Alt.');
    final chk = check(c('K'), 'Zoom In', Bindings());
    expect(chk.refused, isNotNull);
    expect(chk.taken, isEmpty);
  });

  test('check: taken, the text keys, habits and the Redo pair', () {
    final b = Bindings();
    expect(check(c('Ctrl+Alt+K'), 'Zoom In', b).isClear, isTrue);
    expect(check(c('Ctrl+N'), 'New Folder', b).taken, ['New Note']);
    // its own isn't a conflict
    expect(check(c('Ctrl+N'), 'New Note', b).taken, isEmpty);
    expect(check(c('Ctrl+Left'), 'Zoom In', b).fixed, ['goes to the previous word in text']);
    // Ctrl+Q: Quit's everywhere
    expect(check(c('Ctrl+Q'), 'Zoom In', b).warnings.single, 'Ctrl+Q is Quit in nearly every app, and stays Quit in text fields here.');
    // Undo back on its own Ctrl+Z: no warning (taken by nothing else)
    expect(check(c('Ctrl+Z'), 'Undo Typing', b).isClear, isTrue);
    // Ctrl+Y redoes too; for Redo itself it's the same thing
    final y = check(c('Ctrl+Y'), 'Zoom In', b);
    expect(y.taken, isEmpty);
    expect(y.warnings.any((w) => w.contains('Ctrl+Shift+Z')), isTrue);
    expect(check(c('Ctrl+Y'), 'Redo', b).warnings, isEmpty);
    expect(check(c('Ctrl+Alt+T'), 'Title', b).warnings.single, contains('terminal'));
    // once New Note has moved, Ctrl+N is free
    b.set('New Note', c('Ctrl+Alt+N'), 'Ctrl+N');
    expect(check(c('Ctrl+N'), 'New Folder', b).isClear, isTrue);
    expect(check(c('Ctrl+Alt+N'), 'New Folder', b).taken, ['New Note']);
  });

  test('bindings: set, reset, none', () {
    final b = Bindings();
    b.set('New Note', c('Ctrl+Alt+N'), 'Ctrl+N');
    expect(b.shortcut('New Note', 'Ctrl+N'), 'Ctrl+Alt+N');
    expect(b.isCustom('New Note'), isTrue);
    b.set('New Note', c('Ctrl+N'), 'Ctrl+N');
    expect(b.isCustom('New Note'), isFalse);
    b.set('New Note', null, 'Ctrl+N');
    expect(b.shortcut('New Note', 'Ctrl+N'), isNull);
    b.reset('New Note');
    expect(b.shortcut('New Note', 'Ctrl+N'), 'Ctrl+N');
    b.set('Odd', c('F6'), null);
    expect(b.shortcut('Odd', null), 'F6');
    b.set('Odd', null, null);
    expect(b.isEmpty, isTrue);
  });

  test('bindings to and from the desktop\'s key: lines', () {
    final b = Bindings()
      ..set('Title', c('Alt+/'), 'Ctrl+Shift+T')
      ..set('Print…', null, 'Ctrl+P')
      ..set('Odd = 100%', c('F7'), null)
      ..set('Find > Find…', c('Ctrl+Alt+G'), 'Ctrl+F');
    final text = b.toText();
    expect(text, 'key:Find > Find…=Ctrl+Alt+G\nkey:Odd %3D 100%25=F7\nkey:Print…=none\nkey:Title=Alt+/\n');
    final back = Bindings.fromText('author=me\n$text');
    expect(back, b);
    expect(back.shortcut('Print…', 'Ctrl+P'), isNull);
    expect(back.shortcut('Odd = 100%', null), 'F7');
    // (a hand-written one in another order is read in the menus' form)
    expect(Bindings.fromText('key:Title=Shift+Ctrl+y\n').shortcut('Title', 'Ctrl+Shift+T'), 'Ctrl+Shift+Y');
    // and with the settings
    final st = Settings()..bindings = b;
    expect(st.keys, text);
    expect(st.bindings, b);
  });

  test('Swap and Replace', () {
    final b = Bindings();
    // New Folder pressed with New Note's Ctrl+N
    final chk = check(c('Ctrl+N'), 'New Folder', b);
    final Pending p = ('New Folder', c('Ctrl+N'), chk);
    expect(swapText(p, b), 'File > New Note gets Ctrl+Shift+N');
    expect(swapPending(p, b), isTrue);
    expect(b.shortcut('New Folder', 'Ctrl+Shift+N'), 'Ctrl+N');
    expect(b.shortcut('New Note', 'Ctrl+N'), 'Ctrl+Shift+N');
    expect(b.length, 2);
    b.resetAll();
    replacePending(p, b);
    expect(b.shortcut('New Folder', 'Ctrl+Shift+N'), 'Ctrl+N');
    expect(b.shortcut('New Note', 'Ctrl+N'), isNull);
    // no Swap for a command without a shortcut to give
    b
      ..resetAll()
      ..set('Zoom In', null, 'Ctrl+Shift+.');
    final q = ('Zoom In', c('Ctrl+N'), check(c('Ctrl+N'), 'Zoom In', b));
    expect(swapText(q, b), isNull);
    expect(swapPending(q, b), isFalse);
    // a refused one changes nothing
    final r = ('Zoom In', c('K'), check(c('K'), 'Zoom In', b));
    replacePending(r, b);
    expect(b.shortcut('Zoom In', 'Ctrl+Shift+.'), isNull);
    expect(commandFor('K', b), isNull);
  });

  testWidgets('keys.dart runs the shortcut a command has now, and the press types nothing', (t) async {
    final s = AppState(_NoEngine(), '/nonexistent');
    final ran = <String>[];
    s.editorCommand = (cmd) {
      ran.add(cmd);
      return true;
    };
    var newNotes = 0;
    late BuildContext ctx;
    final keys = NotesKeys(s, () => ctx, active: () => true, newNote: () async => newNotes++);
    final handled = <bool>[];
    await t.pumpWidget(
      MaterialApp(
        home: Focus(
          autofocus: true,
          onKeyEvent: (node, e) {
            final h = keys.handle(e);
            if (e is KeyDownEvent) handled.add(h);
            return h ? KeyEventResult.handled : KeyEventResult.ignored;
          },
          child: Builder(
            builder: (c) {
              ctx = c;
              return const SizedBox();
            },
          ),
        ),
      ),
    );
    Future<void> press(List<LogicalKeyboardKey> mods, LogicalKeyboardKey key, {PhysicalKeyboardKey? physical}) async {
      for (final m in mods) {
        await t.sendKeyDownEvent(m);
      }
      await t.sendKeyEvent(key, physicalKey: physical);
      for (final m in mods.reversed) {
        await t.sendKeyUpEvent(m);
      }
    }

    const ctrl = LogicalKeyboardKey.controlLeft, shift = LogicalKeyboardKey.shiftLeft, alt = LogicalKeyboardKey.altLeft;
    await press([ctrl], LogicalKeyboardKey.keyN);
    expect(newNotes, 1);
    // Shift+7 by the key, not its "&"
    await press([ctrl, shift], LogicalKeyboardKey.digit7, physical: PhysicalKeyboardKey.digit7);
    expect(ran, ['bullet']);
    // New Note moved to Alt+N, Title to F5: Ctrl+N does nothing now
    s.settings.bindings = Bindings()
      ..set('New Note', c('Alt+N'), 'Ctrl+N')
      ..set('Title', c('F5'), 'Ctrl+Shift+T');
    handled.clear();
    await press([ctrl], LogicalKeyboardKey.keyN);
    expect(newNotes, 1);
    await press([alt], LogicalKeyboardKey.keyN);
    expect(newNotes, 2);
    await press([], LogicalKeyboardKey.f5);
    expect(ran, ['bullet', 'title']);
    // (the Alt+N press was taken, so it types nothing)
    expect(handled.where((h) => h).length, 2);
    // while a shortcut field waits for keys, nothing runs
    recordingShortcut = true;
    await press([alt], LogicalKeyboardKey.keyN);
    expect(newNotes, 2);
    recordingShortcut = false;
  });

  for (final width in [360.0, 412.0, 800.0]) {
    testWidgets('the page fits ${width.round()} dp; a press gives a shortcut, a taken one asks', (t) async {
      t.view.physicalSize = Size(width, 780);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      final s = AppState(_NoEngine(), '/nonexistent');
      await t.pumpWidget(
        MaterialApp(
          theme: notesTheme(Brightness.light),
          home: Material(child: ShortcutsPage(state: s)),
        ),
      );
      expect(find.text(shortcutsNote), findsOneWidget);
      expect(find.text('Edit'), findsOneWidget);
      // a menu opens; its rows show the shortcuts
      // (menus stay open across pages, as on the desktop)
      if (find.text('Ctrl+Shift+N').evaluate().isEmpty) await t.tap(find.text('File'));
      await t.pump();
      expect(find.text('Ctrl+Shift+N'), findsOneWidget);
      // New Folder's field, then Ctrl+Alt+K
      await t.tap(find.text('Ctrl+Shift+N'));
      await t.pump();
      expect(find.text('Type a shortcut'), findsOneWidget);
      expect(recordingShortcut, isTrue);
      await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await t.sendKeyDownEvent(LogicalKeyboardKey.altLeft);
      // (Ctrl and Alt alone are still waiting)
      await t.pump();
      expect(find.text('Type a shortcut'), findsOneWidget);
      await t.sendKeyEvent(LogicalKeyboardKey.keyK);
      await t.sendKeyUpEvent(LogicalKeyboardKey.altLeft);
      await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await t.pump();
      expect(s.settings.bindings.shortcut('New Folder', 'Ctrl+Shift+N'), 'Ctrl+Alt+K');
      expect(s.settings.keys, 'key:New Folder=Ctrl+Alt+K\n');
      expect(find.text('1 changed'), findsOneWidget);
      // then Ctrl+N, New Note's: the prompt, Swap
      await t.tap(find.text('Ctrl+Alt+K'));
      await t.pump();
      await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await t.sendKeyEvent(LogicalKeyboardKey.keyN);
      await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      await t.pump();
      expect(find.text('Ctrl+N is already the shortcut for File > New Note.'), findsOneWidget);
      await t.tap(find.text('Swap'));
      await t.pump();
      expect(s.settings.bindings.shortcut('New Note', 'Ctrl+N'), 'Ctrl+Alt+K');
      expect(s.settings.bindings.shortcut('New Folder', 'Ctrl+Shift+N'), 'Ctrl+N');
      // Esc cancels a field
      await t.tap(find.text('Ctrl+N'));
      await t.pump();
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await t.pump();
      expect(find.text('Type a shortcut'), findsNothing);
      // the search finds by name or shortcut, every menu open
      await t.enterText(find.byType(TextField), 'zoom');
      await t.pump();
      expect(find.text('Zoom In'), findsOneWidget);
      expect(find.text('New Note'), findsNothing);
      await t.enterText(find.byType(TextField), '');
      await t.pump();
      await t.tap(find.text('Restore Defaults'));
      await t.pump();
      expect(s.settings.bindings.isEmpty, isTrue);
      expect(s.settings.keys, '');
      expect(t.takeException(), isNull);
    });
  }
}

// A hardware keyboard on a tablet: the desktop Notes' keys (as on a Mac, Ctrl standing for Cmd).
// The list (iPad layout, when no text has the caret): ↑ / ↓ move, Home / End, Page Up / Down,
// Shift with them extends a multi-selection, Ctrl+A selects every note, Delete / Backspace
// deletes the selection; Ctrl+Z / Ctrl+Shift+Z undo or redo the library's last action. The
// menus' shortcuts anywhere: Ctrl+N new note, Ctrl+Shift+N new folder, Ctrl+D duplicate, Ctrl+F
// find in note, Ctrl+Alt+F the list's search, Ctrl+1/2/3 list / gallery / attachments, Ctrl+P
// print, Ctrl+K link, Ctrl+Shift+T/H/J/B title / heading / subheading / body, Ctrl+Shift+L
// checklist, Ctrl+Shift+7/8/9 bulleted / dashed / numbered, Ctrl+Shift+0 / . / , zoom. Text
// keeps its own keys while it has the caret (Ctrl+A its text, Ctrl+Z its undo). The menus' keys
// are Settings > Keyboard Shortcuts' (shortcuts.dart): any of them can be given another.
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'export_sheet.dart';
import 'folders.dart';
import 'notes_list.dart';
import 'pdf_export.dart';
import 'shortcuts.dart';
import 'state.dart';

class NotesKeys {
  NotesKeys(this.s, this.context, {required this.active, required this.newNote});
  final AppState s;

  /// The home screen's context (sheets and alerts open from it).
  final BuildContext Function() context;

  /// Whether the home screen is in front (no sheet, menu or alert over it).
  final bool Function() active;
  final Future<void> Function() newNote;

  static const _page = 10;
  static const _system = MethodChannel('app.bramble.notes/system');

  /// Some text has the caret (the note, a field): its keys are its own.
  static bool get _inText => FocusManager.instance.primaryFocus?.context?.findAncestorStateOfType<EditableTextState>() != null;

  bool handle(KeyEvent e) {
    // (a Settings > Keyboard Shortcuts field waiting for keys takes them)
    if (e is KeyUpEvent || recordingShortcut || !active()) return false;
    final k = HardwareKeyboard.instance;
    final ctrl = k.isControlPressed || k.isMetaPressed, shift = k.isShiftPressed;
    final key = e.logicalKey;
    final text = _inText;
    // the menus' shortcuts, as Settings > Keyboard Shortcuts has them (custom, else default):
    // with Ctrl, Alt or a function key; a press that runs one types nothing
    if (e is! KeyUpEvent && maybeShortcut(e)) {
      final chord = chordOf(e);
      final cmd = chord == null ? null : commandFor(chord, s.settings.bindings);
      if (cmd != null && e is KeyDownEvent && _menu(cmd, text: text)) return true;
      // (holding an Alt one down doesn't type its character either)
      if (cmd != null && e is KeyRepeatEvent && !ctrl) return true;
    }
    if (text || !s.columns) return false;
    return _list(key, ctrl: ctrl, shift: shift);
  }

  /// Runs the menu command `cmd` (shortcuts.dart keyCommands' name); whether it ran (a command
  /// that doesn't apply leaves the press to the text or the list).
  bool _menu(String cmd, {required bool text}) {
    bool editor(String command) => s.editorCommand?.call(command) ?? false;
    switch (cmd) {
      case 'Title':
        return editor('title');
      case 'Heading':
        return editor('heading');
      case 'Subheading':
        return editor('subheading');
      case 'Body':
        return editor('body');
      case 'Checklist':
        return editor('check');
      case 'Bulleted List':
        return editor('bullet');
      case 'Dashed List':
        return editor('dash');
      case 'Numbered List':
        return editor('number');
      case 'Zoom In':
        _zoom(1);
        return true;
      case 'Zoom Out':
        _zoom(-1);
        return true;
      case 'Actual Size':
        _zoom(0);
        return true;
      case 'New Folder':
        showNewFolder(context(), s);
        return true;
      case 'New Note':
        newNote();
        return true;
      case 'Duplicate Note' when s.noteId != null:
        s.duplicate(s.noteId!);
        return true;
      case 'Find > Find…':
        if (!editor('find')) s.searchRequest.value++;
        return true;
      case 'Find > Note List Search…':
        s.searchRequest.value++;
        return true;
      case 'Add Link…':
        return editor('link');
      case 'Print…' when s.noteId != null:
        _print(s.noteId!);
        return true;
      // (text keeps its own Undo, Redo and Select All)
      case 'Undo Typing' when !text:
        _undo();
        return true;
      case 'Redo' when !text:
        _redo();
        return true;
      case 'Select All' when !text && s.columns:
        s.pickAll();
        return true;
      case 'as List' || 'as Gallery':
        s.settings.gallery = cmd == 'as Gallery';
        s.settings.save();
        s.changed();
        return true;
      case 'Show Attachments Browser':
        viewAttachments(context(), s, s.lib.notesIn(s.place), s.pickOne);
        return true;
    }
    return false;
  }

  /// The list's keys (the iPad layout, no caret in text).
  bool _list(LogicalKeyboardKey key, {required bool ctrl, required bool shift}) {
    if (key == LogicalKeyboardKey.delete || key == LogicalKeyboardKey.backspace) {
      if (s.picked.isEmpty) return false;
      deleteSelection(context(), s);
      return true;
    }
    if (key == LogicalKeyboardKey.escape && s.selection.length > 1) {
      s.pickOne(s.noteId);
      return true;
    }
    final order = s.listOrder;
    if (order.isEmpty) return false;
    final at = s.noteId == null ? -1 : order.indexOf(s.noteId!);
    final int to;
    switch (key) {
      case LogicalKeyboardKey.arrowDown:
        to = at < 0 ? 0 : at + 1;
      case LogicalKeyboardKey.arrowUp:
        to = at < 0 ? 0 : at - 1;
      case LogicalKeyboardKey.home:
        to = 0;
      case LogicalKeyboardKey.end:
        to = order.length - 1;
      case LogicalKeyboardKey.pageDown:
        to = (at < 0 ? 0 : at) + _page;
      case LogicalKeyboardKey.pageUp:
        to = (at < 0 ? 0 : at) - _page;
      default:
        return false;
    }
    final id = order[to.clamp(0, order.length - 1)];
    if (shift) {
      s.anchor ??= s.noteId ?? id;
      s.pickRange(id);
    } else {
      s.pickOne(id);
    }
    return true;
  }

  Future<void> _undo() async {
    final name = await s.undo.undo();
    s.say(name == null ? 'Nothing to Undo' : 'Undo $name');
  }

  Future<void> _redo() async {
    final name = await s.undo.redo();
    s.say(name == null ? 'Nothing to Redo' : 'Redo $name');
  }

  /// View > Zoom In / Zoom Out / Actual Size: the notes' text size.
  void _zoom(int step) {
    final st = s.settings;
    st.textSize = step == 0 ? 17 : (st.textSize + 2 * step).clamp(13, 25).toDouble();
    st.save();
    s.changed();
  }

  /// Print (Ctrl+P): the note as the PDF export lays it out, to Android's printing.
  Future<void> _print(String id) async {
    if (!Platform.isAndroid) {
      s.say('Printing isn’t available here.');
      return;
    }
    try {
      final r = await s.engine.run('export_files', {'ids': [id], 'format': 'pdf', 'sections': 'expand'}) as Map;
      final notes = (r['notes'] as List).cast<Map>();
      if (notes.isEmpty) return;
      final dir = await Directory.systemTemp.createTemp('notes-print-');
      final name = fileStem(notes.first['title'] as String? ?? '');
      final f = await File('${dir.path}/$name.pdf').writeAsBytes(await notePdf(notes.first));
      await _system.invokeMethod('print', {'path': f.path, 'name': name});
    } catch (e) {
      s.say('Printing failed: $e');
    }
  }
}

tumu
====

[![Crates.io](https://img.shields.io/crates/v/tumu.svg)](https://crates.io/crates/tumu)
[![Actions Status](https://github.com/sile/tumu/workflows/CI/badge.svg)](https://github.com/sile/tumu/actions)
![License](https://img.shields.io/crates/l/tumu)

"tumu (積む)" is Japanese for "to stack".

A terminal multiplexer that stacks sheets instead of splitting panes.

Each sheet is a whole terminal running on its own, stacked in one direction:
the newest on top, the others below it. There are no sessions, windows or
panes to arrange -- you open a sheet, work in it, and close it.

```
$ ls
README.md  src  tests
└ [C-q ...] shell ───────────
$ git status
On branch main
└ kk src/main.rs ────────────
```

Features
--------

- Stacked sheets, arranged automatically
  - a new sheet goes on top and takes the focus
  - old sheets shrink to make room, and grow back when one closes
- Small and made for a small screen
  - designed for Termux and a 6 inch display
  - black and white, no colour
- Mouse and keyboard
  - click a sheet to focus it, scroll to page it
  - `prefix l` or a scroll up opens the sheet's history in an editor
- No server, no configuration file
  - a single process, with the sheets as its children
- Tools in their own sheet
  - diff and grep browsers, and an editor for the history

Installation
------------

```console
$ cargo install tumu
$ tumu --help
```

Basic usage
-----------

```console
$ tumu
```

The first sheet is a shell. A command starts with the prefix key, `Ctrl-q` by
default: press it, then one more key.

```
C-q c    new shell sheet on top
C-q d    diff-browser sheet (mamediff)
C-q s    grep-browser sheet (mamegrep)
C-q n    focus the next sheet        (C-q p: the previous one)
C-q t    move the focused sheet to the top
C-q l    open the focused sheet's history in an editor
C-q y    paste the last copied text
C-q +    widen the focused sheet     (C-q -: narrow it)
C-q z    give the focused sheet almost all the space
C-q w    back to an even split
C-q r    flip the stacking direction (vertical <-> horizontal)
C-q x    menu for the commands that cannot be taken back:
           k  close the focused sheet
           q  quit
```

The prefix character itself is a setting, `--prefix o` for `Ctrl-o`. Running
`tumu --help` lists the other options, each of which has an environment
variable too (`TUMU_PREFIX`, `TUMU_SCROLLBACK`, `TUMU_RATIO`,
`TUMU_ORIENTATION`, and `SHELL` for the shell a sheet runs).

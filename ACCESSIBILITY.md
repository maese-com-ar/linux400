# Accessibility

**Waimanu Linux® distribution**

We aim to make routine operations possible with a keyboard and to keep
the manuals readable at different screen sizes. This alpha has no formal
accessibility certification.

## Terminal

The [console](wiki/CONSOLE.md) uses fixed grids of 80×24 and 132×27
characters. Use Tab and Shift+Tab to move between fields, F1 for help,
F4 for command prompts, PgUp and PgDn for long lists, and F12 to go back.
If a desktop shortcut intercepts a function key, check the terminal
emulator’s key mappings.

Increasing the font size reduces the number of visible columns and rows.
Check the terminal dimensions after zooming. Screen readers may miss
changes when a fixed-position form redraws or updates the status line.
Screen reader behavior across terminal emulators has not been verified.

## Technical library

The [web manuals](https://waimanu.maese.com.ar/) include a skip link,
keyboard navigation, an alphabetical index, narrow-screen layouts and
print styles. The index provides a way to find commands without typing
a search query. Wide tables and literal screen examples may require
horizontal scrolling.

## Report a barrier

Use [Discussions](https://github.com/maese-com-ar/linux400/discussions).
Name the task, screen or page, the step that failed and what would help.
If relevant, include the browser or terminal, dimensions, zoom level,
assistive technology and key sequence. A text description is sufficient.
Omit personal and medical details. Use [private reporting](SECURITY.md)
if the problem might expose protected data.

Linux® is the registered trademark of Linus Torvalds in the U.S. and other countries.

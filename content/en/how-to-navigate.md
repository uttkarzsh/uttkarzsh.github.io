# how to navigate

this site is a small neovim, with lazyvim's keys. on a phone, tap a line to move there and tap `:` at the top right for commands.

## moving

    h j k l       left, down, up, right
    w b e         by word. W B E skip punctuation
    0 $           start, end of the line
    gg G          top, bottom
    { }           previous, next paragraph
    C-d C-u       half a page down, up
    f t ; ,       to a character on the line, and again
    %             the matching bracket
    s             flash: type a few letters, then the red label

the line numbers count from the cursor, so to reach a line 7 down, type `7j`.

## files

    enter         open the link under the cursor
    H L           previous, next tab
    space e       the file explorer
    space ff      find a file
    space fg      search every file's text
    space fb      the open buffers
    space bd      close this tab
    space gl      the project's recent commits, from github

## searching

    / ?           search forward, back
    n N           next, previous match
    * #           the word under the cursor
    esc           stop highlighting

## editing

it all works. `:w` keeps your changes in this browser, `:e!` throws away what you haven't written.

    i a o         insert mode, esc to leave
    v V           select characters, lines, then d c y ~ or p
    d c y         delete, change, yank, then a motion: dw, ciw, yy, d$
    x p u C-r     cut, paste, undo, redo

## commands

    :colorscheme       tokyonight, catppuccin, gruvbox... tab completes
    :language spanish  en español
    :e plonk.md        open a file
    :restart           this file as the site has it, undoing :w
    :help              every key
    :q                 close this tab

press space and wait to see what can follow it.

# quay_terminal

The state of a terminal: it takes the bytes a shell sends and answers with rows of styled text. It draws nothing and
opens no connection. The emulation comes from `alacritty_terminal`.

- `Terminal::feed` takes output, and returns what happened, such as bytes to send back or a new title.
- `Terminal::frame` returns what to draw.
- `Terminal::key` and `Terminal::paste` turn input into the bytes a shell expects.

Programs on the server can't read or change the clipboard of this computer.

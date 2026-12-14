//! X11 CLIPBOARD owner implementing ICCCM `TARGETS`, `TIMESTAMP`, `MULTIPLE` and `INCR`.

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt, CreateWindowAux, EventMask, PropMode,
    Property, PropertyNotifyEvent, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, NONE};

use super::{ClipboardError, Payload};

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        TARGETS,
        TIMESTAMP,
        MULTIPLE,
        INCR,
        ATOM_PAIR,
        UTF8_STRING,
        TEXT,
        PNG: b"image/png",
        PLAIN: b"text/plain",
        PLAIN_UTF8: b"text/plain;charset=utf-8",
    }
}

/// Largest single property write; bigger flavors go through INCR.
const MAX_CHUNK: usize = 256 * 1024;

#[derive(Clone, Copy)]
enum Flavor {
    Png,
    Utf8,
    Latin1,
}

struct Data {
    png: Vec<u8>,
    utf8: Vec<u8>,
    latin1: Vec<u8>,
}

impl Data {
    fn get(&self, flavor: Flavor) -> &[u8] {
        match flavor {
            Flavor::Png => &self.png,
            Flavor::Utf8 => &self.utf8,
            Flavor::Latin1 => &self.latin1,
        }
    }
}

struct Transfer {
    requestor: Window,
    property: Atom,
    flavor: Flavor,
    kind: Atom,
    offset: usize,
}

pub(super) struct Serving {
    conn: RustConnection,
    atoms: Atoms,
    time: u32,
    data: Data,
    chunk: usize,
    transfers: Vec<Transfer>,
}

/// Claims CLIPBOARD and verifies the server granted it.
pub(super) fn publish(payload: Payload) -> Result<Serving, ClipboardError> {
    let (conn, screen_num) = RustConnection::connect(None)?;
    let root = conn.setup().roots[screen_num].root;
    let atoms = Atoms::new(&conn)?.reply()?;
    let window = conn.generate_id()?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_ONLY,
        0,
        &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )?;
    // An empty append yields a PropertyNotify carrying a real server timestamp.
    conn.change_property8(
        PropMode::APPEND,
        window,
        AtomEnum::WM_NAME,
        AtomEnum::STRING,
        &[],
    )?;
    conn.flush()?;
    let time = loop {
        if let Event::PropertyNotify(event) = conn.wait_for_event()?
            && event.window == window
        {
            break event.time;
        }
    };

    conn.set_selection_owner(window, atoms.CLIPBOARD, time)?;
    let owner = conn.get_selection_owner(atoms.CLIPBOARD)?.reply()?.owner;
    if owner != window {
        return Err(ClipboardError(
            "another application kept the X11 clipboard".into(),
        ));
    }

    let chunk = conn
        .maximum_request_bytes()
        .saturating_sub(1024)
        .clamp(1024, MAX_CHUNK);
    let latin1 = payload
        .text
        .chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect();
    Ok(Serving {
        conn,
        atoms,
        time,
        data: Data {
            png: payload.png,
            utf8: payload.text.into_bytes(),
            latin1,
        },
        chunk,
        transfers: Vec::new(),
    })
}

impl Serving {
    /// Answers paste requests until another client takes CLIPBOARD.
    pub(super) fn run(mut self) -> Result<(), ClipboardError> {
        let mut lost = false;
        loop {
            if lost && self.transfers.is_empty() {
                return Ok(());
            }
            match self.conn.wait_for_event()? {
                Event::SelectionRequest(request) => self.on_request(&request)?,
                Event::SelectionClear(clear) if clear.selection == self.atoms.CLIPBOARD => {
                    lost = true;
                }
                Event::PropertyNotify(event) => self.on_property(&event)?,
                // A requestor that vanished mid-INCR will never delete its property.
                Event::DestroyNotify(event) => {
                    self.transfers.retain(|t| t.requestor != event.window);
                }
                _ => {}
            }
        }
    }

    fn flavor(&self, target: Atom) -> Option<(Flavor, Atom)> {
        let atoms = &self.atoms;
        let string: Atom = AtomEnum::STRING.into();
        match target {
            t if t == atoms.PNG => Some((Flavor::Png, atoms.PNG)),
            t if t == atoms.UTF8_STRING || t == atoms.TEXT => {
                Some((Flavor::Utf8, atoms.UTF8_STRING))
            }
            t if t == atoms.PLAIN_UTF8 => Some((Flavor::Utf8, atoms.PLAIN_UTF8)),
            t if t == atoms.PLAIN => Some((Flavor::Utf8, atoms.PLAIN)),
            t if t == string => Some((Flavor::Latin1, string)),
            _ => None,
        }
    }

    fn on_request(&mut self, request: &SelectionRequestEvent) -> Result<(), ClipboardError> {
        // Obsolete clients leave the property unset and expect the target atom.
        let property = if request.property == NONE {
            request.target
        } else {
            request.property
        };
        let served = if request.selection != self.atoms.CLIPBOARD {
            false
        } else if request.target == self.atoms.MULTIPLE {
            self.serve_multiple(request.requestor, property)?
        } else {
            self.store(request.requestor, property, request.target)?
        };
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if served { property } else { NONE },
        };
        self.conn
            .send_event(false, request.requestor, EventMask::NO_EVENT, notify)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Writes `target` into the requestor's property; false when unsupported.
    fn store(
        &mut self,
        requestor: Window,
        property: Atom,
        target: Atom,
    ) -> Result<bool, ClipboardError> {
        if property == NONE {
            return Ok(false);
        }
        if target == self.atoms.TARGETS {
            let targets = [
                self.atoms.TARGETS,
                self.atoms.TIMESTAMP,
                self.atoms.MULTIPLE,
                self.atoms.PNG,
                self.atoms.UTF8_STRING,
                self.atoms.PLAIN_UTF8,
                self.atoms.PLAIN,
                self.atoms.TEXT,
                AtomEnum::STRING.into(),
            ];
            self.conn.change_property32(
                PropMode::REPLACE,
                requestor,
                property,
                AtomEnum::ATOM,
                &targets,
            )?;
            return Ok(true);
        }
        if target == self.atoms.TIMESTAMP {
            self.conn.change_property32(
                PropMode::REPLACE,
                requestor,
                property,
                AtomEnum::INTEGER,
                &[self.time],
            )?;
            return Ok(true);
        }
        let Some((flavor, kind)) = self.flavor(target) else {
            return Ok(false);
        };
        let len = self.data.get(flavor).len();
        if len <= self.chunk {
            self.conn.change_property8(
                PropMode::REPLACE,
                requestor,
                property,
                kind,
                self.data.get(flavor),
            )?;
            return Ok(true);
        }
        self.conn.change_window_attributes(
            requestor,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::PROPERTY_CHANGE | EventMask::STRUCTURE_NOTIFY),
        )?;
        self.conn.change_property32(
            PropMode::REPLACE,
            requestor,
            property,
            self.atoms.INCR,
            &[u32::try_from(len).unwrap_or(u32::MAX)],
        )?;
        self.transfers
            .retain(|t| t.requestor != requestor || t.property != property);
        self.transfers.push(Transfer {
            requestor,
            property,
            flavor,
            kind,
            offset: 0,
        });
        Ok(true)
    }

    fn serve_multiple(
        &mut self,
        requestor: Window,
        property: Atom,
    ) -> Result<bool, ClipboardError> {
        let reply = self
            .conn
            .get_property(false, requestor, property, self.atoms.ATOM_PAIR, 0, 1024)?
            .reply()?;
        let mut pairs: Vec<u32> = reply.value32().map(Iterator::collect).unwrap_or_default();
        let (conversions, trailing) = pairs.as_chunks_mut::<2>();
        if conversions.is_empty() || !trailing.is_empty() || reply.bytes_after != 0 {
            return Ok(false);
        }
        for pair in conversions {
            if pair[1] == property || !self.store(requestor, pair[1], pair[0])? {
                pair[1] = NONE;
            }
        }
        self.conn.change_property32(
            PropMode::REPLACE,
            requestor,
            property,
            self.atoms.ATOM_PAIR,
            &pairs,
        )?;
        Ok(true)
    }

    /// Sends the next INCR chunk once the requestor has consumed the previous one.
    fn on_property(&mut self, event: &PropertyNotifyEvent) -> Result<(), ClipboardError> {
        if event.state != Property::DELETE {
            return Ok(());
        }
        let Some(index) = self
            .transfers
            .iter()
            .position(|t| t.requestor == event.window && t.property == event.atom)
        else {
            return Ok(());
        };
        let transfer = &mut self.transfers[index];
        let data = self.data.get(transfer.flavor);
        let end = (transfer.offset + self.chunk).min(data.len());
        self.conn.change_property8(
            PropMode::REPLACE,
            transfer.requestor,
            transfer.property,
            transfer.kind,
            &data[transfer.offset..end],
        )?;
        self.conn.flush()?;
        // A zero-length chunk, already sent, ends the transfer.
        if transfer.offset == end {
            self.transfers.swap_remove(index);
        } else {
            transfer.offset = end;
        }
        Ok(())
    }
}

/// These tests need an X server and are skipped by default. Run them headless with:
///
/// ```sh
/// xvfb-run -a cargo test -p scattershot clipboard::linux::x11 -- --ignored
/// ```
///
/// For an end-to-end check of the helper process, run the same Xvfb session with
/// `scattershot` copying a screenshot, then verify persistence after it exits:
/// `xclip -selection clipboard -t image/png -o | file -` and
/// `xclip -selection clipboard -o`.
#[cfg(test)]
mod tests {
    use std::thread;

    use x11rb::protocol::xproto::GetPropertyReply;

    use super::*;

    struct Requestor {
        conn: RustConnection,
        window: Window,
        property: Atom,
    }

    impl Requestor {
        fn new(atoms: &Atoms) -> Self {
            let (conn, screen_num) = RustConnection::connect(None).unwrap();
            let root = conn.setup().roots[screen_num].root;
            let window = conn.generate_id().unwrap();
            conn.create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                0,
                &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .unwrap();
            conn.flush().unwrap();
            Self {
                conn,
                window,
                property: atoms.PNG,
            }
        }

        fn take(&self) -> GetPropertyReply {
            self.conn
                .get_property(true, self.window, self.property, AtomEnum::ANY, 0, 1 << 24)
                .unwrap()
                .reply()
                .unwrap()
        }

        /// Pastes `target`, following INCR when the owner chooses it.
        fn paste(&self, atoms: &Atoms, target: Atom) -> Option<(Atom, Vec<u8>)> {
            self.conn
                .convert_selection(
                    self.window,
                    atoms.CLIPBOARD,
                    target,
                    self.property,
                    x11rb::CURRENT_TIME,
                )
                .unwrap();
            self.conn.flush().unwrap();
            loop {
                if let Event::SelectionNotify(event) = self.conn.wait_for_event().unwrap() {
                    if event.property == NONE {
                        return None;
                    }
                    break;
                }
            }
            let first = self.take();
            if first.type_ != atoms.INCR {
                return Some((first.type_, first.value));
            }
            let mut bytes = Vec::new();
            loop {
                let Event::PropertyNotify(event) = self.conn.wait_for_event().unwrap() else {
                    continue;
                };
                if event.window != self.window
                    || event.atom != self.property
                    || event.state != Property::NEW_VALUE
                {
                    continue;
                }
                let part = self.take();
                if part.value.is_empty() {
                    return Some((target, bytes));
                }
                bytes.extend_from_slice(&part.value);
            }
        }
    }

    fn big_png() -> Vec<u8> {
        (0..5 * 1024 * 1024 + 7)
            .map(|i: u32| (i % 251) as u8)
            .collect()
    }

    #[test]
    #[ignore = "needs an X server: xvfb-run -a cargo test -- --ignored clipboard::linux::x11"]
    fn serves_text_small_and_multi_megabyte_png_then_yields_ownership() {
        let png = big_png();
        let serving = publish(Payload {
            png: png.clone(),
            text: "prompt ✓".into(),
        })
        .unwrap();
        let atoms = Atoms::new(&serving.conn).unwrap().reply().unwrap();
        let server = thread::spawn(move || serving.run());

        let requestor = Requestor::new(&atoms);
        let (kind, value) = requestor.paste(&atoms, atoms.UTF8_STRING).unwrap();
        assert_eq!(kind, atoms.UTF8_STRING);
        assert_eq!(value, "prompt ✓".as_bytes());
        let (_, latin1) = requestor.paste(&atoms, AtomEnum::STRING.into()).unwrap();
        assert_eq!(latin1, b"prompt ?");
        assert!(requestor.paste(&atoms, atoms.TEXT).is_some());
        assert!(requestor.paste(&atoms, atoms.INCR).is_none());

        let (kind, value) = requestor.paste(&atoms, atoms.PNG).unwrap();
        assert_eq!(kind, atoms.PNG);
        assert!(value == png, "INCR PNG differs ({} bytes)", value.len());
        // Another paste proves the owner survives completed INCR transfers.
        let (_, again) = requestor.paste(&atoms, atoms.PNG).unwrap();
        assert!(again == png);

        let (_, targets) = requestor.paste(&atoms, atoms.TARGETS).unwrap();
        let targets: Vec<u32> = targets
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_ne_bytes)
            .collect();
        assert!(targets.contains(&atoms.PNG) && targets.contains(&atoms.UTF8_STRING));

        let pairs = [atoms.UTF8_STRING, atoms.PLAIN, atoms.INCR, atoms.TEXT];
        requestor
            .conn
            .change_property32(
                PropMode::REPLACE,
                requestor.window,
                requestor.property,
                atoms.ATOM_PAIR,
                &pairs,
            )
            .unwrap();
        let (kind, reply) = requestor.paste(&atoms, atoms.MULTIPLE).unwrap();
        assert_eq!(kind, atoms.ATOM_PAIR);
        let returned = reply
            .as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_ne_bytes);
        assert!(returned.eq([atoms.UTF8_STRING, atoms.PLAIN, atoms.INCR, NONE]));
        let text = requestor
            .conn
            .get_property(true, requestor.window, atoms.PLAIN, AtomEnum::ANY, 0, 64)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(text.value, "prompt ✓".as_bytes());

        // A new owner ends the helper.
        requestor
            .conn
            .set_selection_owner(requestor.window, atoms.CLIPBOARD, x11rb::CURRENT_TIME)
            .unwrap();
        requestor.conn.flush().unwrap();
        server.join().unwrap().unwrap();
    }
}

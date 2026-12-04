//! A home that changes a file while it sends it: the comparison sees a
//! discard, never the same.

use super::*;

/// A home that answers one large file's `Get` itself: its entry, a first
/// chunk, then the rest or a discard (the file changed while home read it).
struct Scripted {
    entry: Entry,
    bytes: Vec<u8>,
    discard: bool,
}

impl HomeLink for Scripted {
    fn call(&self, r: HomeRequest) -> crate::Result<HomeReply> {
        Err(crate::Error::Remote(format!("not scripted: {r:?}")))
    }

    fn open_data(&self, _rel: &str) -> crate::Result<DataLink<'_>> {
        let (leaf, mut home) = Conn::pair()?;
        Ok(DataLink {
            conn: leaf,
            serve: Some(Box::new(move || {
                let mut step = || -> crate::Result<()> {
                    session::hello(&mut home)?;
                    home.send(&Frame::new(Kind::Ready, vec![]))?;
                    home.recv()?.expect(Kind::Get)?;
                    let half = self.bytes.len() / 2;
                    let mut frames = vec![
                        Frame::json(Kind::FileStart, &self.entry)?,
                        Frame::new(Kind::Chunk, self.bytes[..half].to_vec()),
                    ];
                    frames.extend(match self.discard {
                        true => vec![Frame::new(Kind::FileDiscard, vec![])],
                        false => vec![
                            Frame::new(Kind::Chunk, self.bytes[half..].to_vec()),
                            Frame::new(Kind::FileEnd, vec![]),
                        ],
                    });
                    for f in frames {
                        home.send(&f)?;
                        home.recv()?.expect(Kind::Ack)?;
                    }
                    home.send(&Frame::new(Kind::Done, vec![]))?;
                    home.recv()?.expect(Kind::Done)?;
                    Ok(())
                };
                step().unwrap();
            })),
        })
    }
}

#[test]
fn a_file_home_discards_partway_is_not_the_same() {
    for discard in [false, true] {
        let fx = Fx::new();
        both(&fx, "big.bin", &bytes(BIG, 6), &bytes(BIG, 6));
        let p = pairs(&fx, &["big.bin"]);
        let link = Scripted {
            entry: p[0].0.clone(),
            bytes: bytes(BIG, 6),
            discard,
        };
        let got = same(&fx, &link, 1, &p);
        assert_eq!(got.is_empty(), discard, "discard {discard}: {got:?}");
    }
}

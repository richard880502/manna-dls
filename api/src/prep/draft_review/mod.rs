//! 初稿檢核: a teacher's own draft worksheet, read into blocks (`blocks`, with `ocr` for an
//! uploaded PDF and `upload` for the file), checked against SIOP (`check`), its checks carried
//! onto later versions (`carry`), and a converted worksheet's link back to it (`origin`). Its
//! tables are read and written in `store`; the use cases that write are in `service`.

pub(crate) mod blocks;
pub(crate) mod carry;
pub(crate) mod check;
pub(crate) mod ocr;
pub mod origin;
pub(crate) mod service;
pub(crate) mod store;
pub mod upload;

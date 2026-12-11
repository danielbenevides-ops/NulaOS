use std::io::{Read, Cursor};
use std::fs::File;
use zstd::stream::read::Decoder as ZstdDecoder;

fn main() {
    let mut file = File::open(r"H:\testpkg-1.0_1.x86_64.xbps").unwrap();
    let mut data = Vec::new();
    file.read_to_end(&mut data).unwrap();
    
    println!("File size: {}", data.len());
    println!("Magic bytes: {:02X} {:02X} {:02X} {:02X}", data[0], data[1], data[2], data[3]);
    
    let cursor = Cursor::new(data);
    let mut decoder = ZstdDecoder::new(cursor).unwrap();
    let mut decompressed = Vec::new();
    decoder.read_to_end(&mut decompressed).unwrap();
    
    println!("Decompressed size: {}", decompressed.len());
}
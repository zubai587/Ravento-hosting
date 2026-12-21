use serde_json::json;
use std::io;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

async fn read_varint(stream: &mut TcpStream) -> io::Result<i32> {
    let mut num_read = 0;
    let mut result: i32 = 0;
    loop {
        let mut buf = [0u8; 1];
        stream.read_exact(&mut buf).await?;
        let byte = buf[0];
        result |= ((byte & 0b0111_1111) as i32) << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "VarInt too big"));
        }
        if (byte & 0b1000_0000) == 0 {
            break;
        }
    }
    Ok(result)
}

fn encode_varint(mut value: i32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let mut temp = (value & 0b0111_1111) as u8;
        value = ((value as u32) >> 7) as i32;
        if value != 0 {
            temp |= 0b1000_0000;
        }
        out.push(temp);
        if value == 0 {
            break;
        }
    }
    out
}

fn encode_string(s: &str) -> Vec<u8> {
    let bytes = s.as_bytes();
    let mut out = encode_varint(bytes.len() as i32);
    out.extend_from_slice(bytes);
    out
}

async fn write_packet(stream: &mut TcpStream, packet_id: i32, payload: &[u8]) -> io::Result<()> {
    let mut body = encode_varint(packet_id);
    body.extend_from_slice(payload);
    let mut frame = encode_varint(body.len() as i32);
    frame.extend_from_slice(&body);
    stream.write_all(&frame).await
}

async fn handle_client(mut stream: TcpStream) -> io::Result<()> {
    let length = read_varint(&mut stream).await?;
    if length <= 0 {
        return Ok(());
    }
    let mut packet = vec![0u8; length as usize];
    stream.read_exact(&mut packet).await?;
    if packet.first().copied() != Some(0x00) {
        return Ok(());
    }

    if *packet.last().unwrap_or(&0) == 1 {
        let _req_len = read_varint(&mut stream).await?;
        let mut req_buf = [0u8; 1];
        let _ = stream.read_exact(&mut req_buf).await;

        let status_json = json!({
            "version": { "name": "Rust-Proto-0.1", "protocol": 767 },
            "players": { "max": 20, "online": 0, "sample": [] },
            "description": { "text": "Rust on Android (Status OK)" }
        })
        .to_string();

        write_packet(&mut stream, 0x00, &encode_string(&status_json)).await?;

        if let Ok(ping_len) = read_varint(&mut stream).await {
            if ping_len > 0 {
                let mut ping_buf = vec![0u8; ping_len as usize];
                if stream.read_exact(&mut ping_buf).await.is_ok() && ping_buf.first() == Some(&0x01) {
                    write_packet(&mut stream, 0x01, &ping_buf[1..]).await?;
                }
            }
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> io::Result<()> {
    let listener = TcpListener::bind("0.0.0.0:25565").await?;
    println!("Listening on 0.0.0.0:25565");
    loop {
        let (stream, peer) = listener.accept().await?;
        println!("Connection from {peer}");
        tokio::spawn(async move {
            let _ = handle_client(stream).await;
        });
    }
}

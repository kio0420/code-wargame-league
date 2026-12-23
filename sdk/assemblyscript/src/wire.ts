/** docs/ABI.md 規定的二進位格式。 */

export class Reader {
  private at: i32 = 8;

  /** 格式不符代表版本不合，直接中止。 */
  constructor(private bytes: Uint8Array, message: u8) {
    assert(bytes[0] == 67 && bytes[1] == 87 && bytes[2] == 76, "開頭不是 CWL");
    assert(bytes[3] == 1, "ABI 版本不合");
    assert(bytes[4] == message, "訊息種類不對");
  }

  u8(): i32 { return this.bytes[this.at++]; }
  bool(): bool { return this.u8() != 0; }
  u16(): i32 { return this.u8() | (this.u8() << 8); }
  u32(): u32 { return <u32>this.u16() | (<u32>this.u16() << 16); }
  u64(): u64 { return <u64>this.u32() | (<u64>this.u32() << 32); }
}

export class Writer {
  private bytes: u8[] = [67, 87, 76, 1];

  constructor(message: u8) {
    this.u8(message);
    for (let i = 0; i < 3; i++) this.u8(0);
  }

  u8(value: i32): void { this.bytes.push(<u8>value); }

  u16(value: i32): void {
    this.u8(value & 255);
    this.u8(value >> 8);
  }

  finish(): Uint8Array {
    const out = new Uint8Array(this.bytes.length);
    out.set(this.bytes);
    return out;
  }
}

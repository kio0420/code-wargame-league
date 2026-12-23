//! 指揮官的輸出：部署與每回合命令。
use alloc::vec::Vec;

use game_core::{Command, Order, Placement};

use crate::wire::{DecodeError, Message, Reader, Writer};

const HOLD: u8 = 0;
const MOVE: u8 = 1;
const ATTACK: u8 = 2;
const FORTIFY: u8 = 3;
const BUILD_BRIDGE: u8 = 4;

pub fn encode_force(force: &[Placement]) -> Vec<u8> {
    let mut w = Writer::new(Message::Force);
    w.count(force.len());
    for p in force {
        w.u8(p.kind as u8);
        w.cell(p.pos);
    }
    w.finish()
}

pub fn decode_force(bytes: &[u8]) -> Result<Vec<Placement>, DecodeError> {
    let mut r = Reader::new(bytes, Message::Force)?;
    let count = r.u16()?;
    let force = r.list(count.into(), |r| {
        Ok(Placement {
            kind: r.kind()?,
            pos: r.cell()?,
        })
    })?;
    r.finish()?;
    Ok(force)
}

/// 移動路徑超過 255 格時只寫入前 255 格；合法的路徑最多 10 格。
pub fn encode_orders(orders: &[Order]) -> Vec<u8> {
    let mut w = Writer::new(Message::Orders);
    w.count(orders.len());
    for o in orders {
        w.u16(o.unit);
        match &o.command {
            Command::Hold => w.u8(HOLD),
            Command::Move(path) => {
                w.u8(MOVE);
                let path = &path[..path.len().min(255)];
                w.u8(path.len() as u8);
                path.iter().for_each(|&h| w.cell(h));
            }
            Command::Attack(at) => {
                w.u8(ATTACK);
                w.cell(*at);
            }
            Command::Fortify => w.u8(FORTIFY),
            Command::BuildBridge(at) => {
                w.u8(BUILD_BRIDGE);
                w.cell(*at);
            }
        }
    }
    w.finish()
}

/// 只檢查格式。命令是否合法由規則引擎判斷，不合法的視為待命。
pub fn decode_orders(bytes: &[u8]) -> Result<Vec<Order>, DecodeError> {
    let mut r = Reader::new(bytes, Message::Orders)?;
    let count = r.u16()?;
    let orders = r.list(count.into(), |r| {
        let unit = r.u16()?;
        let command = match r.u8()? {
            HOLD => Command::Hold,
            MOVE => {
                let steps = r.u8()?;
                Command::Move(r.list(steps.into(), Reader::cell)?)
            }
            ATTACK => Command::Attack(r.cell()?),
            FORTIFY => Command::Fortify,
            BUILD_BRIDGE => Command::BuildBridge(r.cell()?),
            other => return Err(DecodeError::UnknownCommand(other)),
        };
        Ok(Order { unit, command })
    })?;
    r.finish()?;
    Ok(orders)
}

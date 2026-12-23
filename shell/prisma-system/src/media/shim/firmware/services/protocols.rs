//! Bounded guest protocol database. Interface pointers are guest values only.
use super::*;
type Guid = [u8; 16];
const FIRST: u64 = 0x23000;
const LIMIT: usize = 64;
const BATCH: usize = 16;

#[derive(Default)]
pub(super) struct Protocols {
    entries: Vec<(u64, Guid, u64)>,
    opens: Vec<Open>,
}

fn arg(m: &mut Machine, i: usize) -> Result<u64> {
    if let Some(&reg) = [RCX, RDX, R8, R9].get(i) {
        return Ok(m.frame.gpr[reg]);
    }
    // Return address plus four register home slots precede the fifth argument.
    let at = m.frame.gpr[RSP]
        .checked_add((i as u64 + 1) * 8)
        .ok_or(Error::Address)?;
    Ok(u64::from_le_bytes(m.load(at, 0)?))
}

impl Services<'_> {
    fn handles(&self) -> Vec<u64> {
        let mut handles = vec![HANDLE, DEVICE, console::HANDLE, input::HANDLE];
        if self.optical.is_some() {
            handles.push(optical::DRIVE);
        }
        for &(h, _, _) in &self.protocols.entries {
            if !handles.contains(&h) {
                handles.push(h);
            }
        }
        handles
    }

    fn interface(&self, h: u64, key: Guid) -> Option<u64> {
        match (h, key) {
            (optical::DRIVE, DEVICE_PATH) if self.optical.is_some() => Some(optical::PATH),
            (optical::DRIVE, optical::GUID) if self.optical.is_some() => Some(optical::DISC),
            (DEVICE, optical::GUID) if self.optical.is_some() => Some(optical::PARTITION),
            (input::HANDLE, input::GUID) => Some(input::PROTOCOL),
            (console::HANDLE, console::GUID) => Some(console::PROTOCOL),
            (HANDLE, LOADED_IMAGE) => Some(IMAGE),
            (DEVICE, fs::GUID) if self.files.is_some() => Some(fs::PROTOCOL),
            (DEVICE, DEVICE_PATH) => Some(CD_PATH),
            _ => self
                .protocols
                .entries
                .iter()
                .find(|&&(handle, g, _)| h == handle && g == key)
                .map(|x| x.2),
        }
    }

    pub(super) fn locate(&self, m: &mut Machine) -> Result<u64> {
        let query = m.frame.gpr[RCX] as u32;
        let guid = m.frame.gpr[RDX];
        let size = m.frame.gpr[R9];
        let mut handles = self.handles();
        match query {
            0 => {}
            2 if guid != 0 => {
                let key = m.load::<16>(guid, 0)?;
                handles.retain(|&h| self.interface(h, key).is_some());
            }
            _ => return Ok(INVALID),
        }
        if handles.is_empty() {
            return Ok(MISSING);
        }
        let list: Vec<_> = handles.into_iter().flat_map(u64::to_le_bytes).collect();
        let dest = fifth(m)?;
        output(m, size, dest, &list, None)
    }

    pub(super) fn lookup(&self, m: &mut Machine) -> Result<u64> {
        let a = m.frame.gpr[RCX];
        let b = m.frame.gpr[RDX];
        let out = m.frame.gpr[R8];
        if a == 0 || out == 0 {
            return Ok(INVALID);
        }
        let ptr = if m.rip == HANDLE_PROTOCOL {
            if b == 0 || !self.handles().contains(&a) {
                return Ok(INVALID);
            }
            let Some(ptr) = self.interface(a, m.load(b, 0)?) else {
                return Ok(UNSUPPORTED);
            };
            ptr
        } else {
            if b != 0 {
                return Ok(UNSUPPORTED);
            }
            let key = m.load(a, 0)?;
            let Some(ptr) = self
                .handles()
                .into_iter()
                .find_map(|h| self.interface(h, key))
            else {
                m.store(out, &0u64.to_le_bytes(), 0)?;
                return Ok(MISSING);
            };
            ptr
        };
        m.store(out, &ptr.to_le_bytes(), 0)?;
        Ok(0)
    }

    pub(super) fn change_protocols(&mut self, m: &mut Machine) -> Result<u64> {
        let install = m.rip == ADD_PROTOCOLS;
        let first = m.frame.gpr[RCX];
        if first == 0 {
            return Ok(INVALID);
        }
        let old = if install {
            u64::from_le_bytes(m.load(first, 0)?)
        } else {
            first
        };
        let handles = self.handles();
        let h = if old == 0 {
            let Some(h) = (0..LIMIT)
                .map(|i| FIRST + i as u64 * 16)
                .find(|h| !handles.contains(h))
            else {
                return Ok(EXHAUSTED);
            };
            h
        } else if handles.contains(&old) {
            old
        } else {
            return Ok(INVALID);
        };
        // Preflight the entire varargs list before exposing any change.
        let mut batch = Vec::new();
        loop {
            let index = 1 + 2 * batch.len();
            let guid = arg(m, index)?;
            if guid == 0 {
                break;
            }
            if batch.len() == BATCH {
                return Ok(EXHAUSTED);
            }
            let key = m.load::<16>(guid, 0)?;
            let ptr = arg(m, index + 1)?;
            if ptr >= m.ram.len() as u64 || batch.iter().any(|&(_, k, _)| k == key) {
                return Ok(INVALID);
            }
            let entry = (h, key, ptr);
            if install {
                if self.interface(h, key).is_some() {
                    return Ok(INVALID);
                }
                if key == DEVICE_PATH {
                    return Ok(UNSUPPORTED);
                }
            } else if !self.protocols.entries.contains(&entry) {
                return Ok(INVALID);
            }
            batch.push(entry);
        }
        if batch.is_empty() {
            return Ok(INVALID);
        }
        if install {
            if batch.len() + self.protocols.entries.len() > LIMIT {
                return Ok(EXHAUSTED);
            }
            m.store(first, &h.to_le_bytes(), 0)?;
            self.protocols.entries.extend(batch);
        } else {
            self.protocols.entries.retain(|item| !batch.contains(item));
            self.protocols
                .opens
                .retain(|o| !batch.iter().any(|&(h, g, _)| h == o.handle && g == o.guid));
        }
        Ok(0)
    }

    pub(crate) fn installed(&self) -> usize {
        self.protocols.entries.len()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Open {
    handle: u64,
    guid: Guid,
    agent: u64,
    controller: u64,
    attributes: u32,
}

impl Services<'_> {
    pub(super) fn access(&mut self, m: &mut Machine) -> Result<u64> {
        let handle = m.frame.gpr[RCX];
        let key = m.frame.gpr[RDX];
        let handles = self.handles();
        if key == 0 || !handles.contains(&handle) {
            return Ok(INVALID);
        }
        let guid = m.load::<16>(key, 0)?;
        if m.rip == CLOSE_PROTOCOL {
            let agent = m.frame.gpr[R8];
            let controller = m.frame.gpr[R9];
            if !handles.contains(&agent) || controller != 0 && !handles.contains(&controller) {
                return Ok(INVALID);
            }
            let n = self.protocols.opens.len();
            self.protocols.opens.retain(|o| {
                (o.handle, o.guid, o.agent, o.controller) != (handle, guid, agent, controller)
            });
            return Ok(if self.protocols.opens.len() == n {
                MISSING
            } else {
                0
            });
        }
        let out = m.frame.gpr[R8];
        let agent = m.frame.gpr[R9];
        let controller = arg(m, 4)?;
        let attributes = arg(m, 5)? as u32;
        if !matches!(attributes, 1 | 2 | 4) {
            return Ok(if matches!(attributes, 8 | 16 | 32 | 48) {
                UNSUPPORTED
            } else {
                INVALID
            });
        }
        let test = attributes == 4;
        if !test && out == 0
            || agent != 0 && !handles.contains(&agent)
            || controller != 0 && !handles.contains(&controller)
        {
            return Ok(INVALID);
        }
        let Some(ptr) = self.interface(handle, guid) else {
            if !test {
                m.store(out, &0u64.to_le_bytes(), 0)?;
            }
            return Ok(UNSUPPORTED);
        };
        let open = Open {
            handle,
            guid,
            agent,
            controller,
            attributes,
        };
        let record = agent != 0 && !self.protocols.opens.contains(&open);
        if record && self.protocols.opens.len() == LIMIT {
            return Ok(EXHAUSTED);
        }
        if !test {
            m.store(out, &ptr.to_le_bytes(), 0)?;
        }
        if record {
            self.protocols.opens.push(open);
        }
        Ok(0)
    }
}

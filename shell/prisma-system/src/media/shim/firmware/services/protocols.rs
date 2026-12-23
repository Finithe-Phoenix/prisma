//! Bounded guest protocol database. Interface pointers are guest values only.
use super::*;
type Guid = [u8; 16];
// The vendor media path published by Parrot GRUB for Linux's initrd.
const INITRD: [u8; 24] = [
    4, 3, 20, 0, 0x27, 0xe4, 0x68, 0x55, 0xfc, 0x68, 0x3d, 0x4f, 0xac, 0x74, 0xca, 0x55, 0x52,
    0x31, 0xcc, 0x68, 0x7f, 0xff, 4, 0,
];
const LOAD_FILE2: Guid = [
    0xc1, 0xc0, 6, 0x40, 0xb3, 0xfc, 0x3e, 0x40, 0x99, 0x6d, 0x4a, 0x6c, 0x87, 0x24, 0xe0, 0x6d,
];
const ALREADY_STARTED: u64 = 1 << 63 | 20;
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

    pub(super) fn locate(&mut self, m: &mut Machine) -> Result<u64> {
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
        if m.rip == LOCATE_HANDLE && handles.is_empty() {
            return Ok(MISSING);
        }
        let list: Vec<_> = handles.into_iter().flat_map(u64::to_le_bytes).collect();
        let dest = fifth(m)?;
        if m.rip == LOCATE_HANDLE {
            return output(m, size, dest, &list, None);
        }
        // LocateHandleBuffer returns a count and an owned pool allocation.
        if size == 0 || dest == 0 || size.abs_diff(dest) < 8 {
            return Ok(INVALID);
        }
        m.check_write(size, 8)?;
        m.check_write(dest, 8)?;
        if list.is_empty() {
            m.store(size, &0u64.to_le_bytes(), 0)?;
            m.store(dest, &0u64.to_le_bytes(), 0)?;
            return Ok(MISSING);
        }
        let Some((base, len)) = self.pool_slot(list.len() as u64) else {
            return Ok(EXHAUSTED);
        };
        if [size, dest]
            .iter()
            .any(|&ptr| ptr < base + len && ptr.saturating_add(8) > base)
        {
            return Ok(INVALID);
        }
        m.store(base, &list, 0)?;
        m.store(size, &(len / 8).to_le_bytes(), 0)?;
        m.store(dest, &base.to_le_bytes(), 0)?;
        self.pool.insert(base, len);
        Ok(0)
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

    pub(crate) fn initrd_loader(&self, m: &mut Machine) -> Result<Option<u64>> {
        for &(handle, key, ptr) in &self.protocols.entries {
            if key == DEVICE_PATH && m.load::<24>(ptr, 0)? == INITRD {
                if let Some(file) = self.interface(handle, LOAD_FILE2) {
                    return Ok(Some(u64::from_le_bytes(m.load(file, 0)?)));
                }
            }
        }
        Ok(None)
    }

    // The only dynamic device path admitted by this board is Linux's initrd.
    pub(super) fn locate_device_path(&self, m: &mut Machine) -> Result<u64> {
        let guid = m.frame.gpr[RCX];
        let slot = m.frame.gpr[RDX];
        let out = m.frame.gpr[R8];
        if guid == 0 || slot == 0 || out == 0 || slot.abs_diff(out) < 8 {
            return Ok(INVALID);
        }
        let path = u64::from_le_bytes(m.load(slot, 0)?);
        if path == 0 {
            return Ok(INVALID);
        }
        let key = m.load::<16>(guid, 0)?;
        if key != LOAD_FILE2
            || m.load::<4>(path, 0)? != INITRD[..4]
            || m.load::<24>(path, 0)? != INITRD
        {
            return Ok(MISSING);
        }
        for &(handle, g, ptr) in &self.protocols.entries {
            if g == DEVICE_PATH
                && m.load::<24>(ptr, 0)? == INITRD
                && self.interface(handle, key).is_some()
            {
                // Advance past the vendor node only. LoadFile2 receives the end node.
                let rest = path.checked_add(20).ok_or(Error::Address)?;
                m.check_write(slot, 8)?;
                m.check_write(out, 8)?;
                m.store(out, &handle.to_le_bytes(), 0)?;
                m.store(slot, &rest.to_le_bytes(), 0)?;
                return Ok(0);
            }
        }
        Ok(MISSING)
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
                    if ptr == 0 {
                        return Ok(INVALID);
                    }
                    if m.load::<24>(ptr, 0)? != INITRD {
                        return Ok(UNSUPPORTED);
                    }
                    // Only this path is supported on dynamically created handles.
                    if self
                        .protocols
                        .entries
                        .iter()
                        .any(|&(_, k, _)| k == DEVICE_PATH)
                    {
                        return Ok(ALREADY_STARTED);
                    }
                }
                if key == LOAD_FILE2 && (ptr == 0 || u64::from_le_bytes(m.load(ptr, 0)?) == 0) {
                    return Ok(INVALID);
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

#[test]
fn efi_initrd_path_registration_is_atomic_and_unique() {
    let mut m = Machine::try_new(2 << 20).unwrap();
    m.identity64().unwrap();
    let mut fw = Services::new();
    let slot = 0x18000;
    let path = 0x18ff8;
    m.rip = ADD_PROTOCOLS;
    m.frame.gpr[RCX] = slot;
    m.frame.gpr[RDX] = 0x18100;
    m.frame.gpr[R8] = path;
    m.frame.gpr[R9] = 0x18200;
    m.frame.gpr[RSP] = 0x1a000;
    m.ram.write(0x18100, &DEVICE_PATH).unwrap();
    m.ram.write(0x18200, &LOAD_FILE2).unwrap();
    m.ram.write(0x1a028, &0x18300u64.to_le_bytes()).unwrap();
    m.ram.write(0x18300, &0x70000u64.to_le_bytes()).unwrap();
    m.ram.write(path, &INITRD).unwrap();
    m.ram.write(path + 23, &[1]).unwrap();
    assert_eq!(fw.change_protocols(&mut m), Ok(UNSUPPORTED));
    assert_eq!(fw.installed(), 0);
    assert_eq!(m.ram.word(slot), Ok(0));
    m.ram.write(path, &INITRD).unwrap();
    m.ram.write(0x1a028, &0u64.to_le_bytes()).unwrap();
    assert_eq!(fw.change_protocols(&mut m), Ok(INVALID));
    assert_eq!(fw.installed(), 0);
    m.ram.write(0x1a028, &0x18300u64.to_le_bytes()).unwrap();
    assert_eq!(fw.change_protocols(&mut m), Ok(0));
    let h = m.ram.word(slot).unwrap();
    assert_eq!(fw.installed(), 2);
    assert_eq!(fw.initrd_loader(&mut m), Ok(Some(0x70000)));
    m.frame.gpr[RCX] = slot + 8;
    assert_eq!(fw.change_protocols(&mut m), Ok(ALREADY_STARTED));
    assert_eq!(m.ram.word(slot + 8), Ok(0));
    assert_eq!(fw.installed(), 2);
    let saved = m.frame.gpr;
    m.frame.gpr[RCX] = 0x18200;
    m.frame.gpr[RDX] = slot + 16;
    m.frame.gpr[R8] = 0x1fffff;
    m.ram.write(slot + 16, &0x1c000u64.to_le_bytes()).unwrap();
    m.ram.write(0x1c000, &INITRD).unwrap();
    assert!(matches!(
        fw.locate_device_path(&mut m),
        Err(Error::PageFault(_))
    ));
    assert_eq!(m.ram.word(slot + 16), Ok(0x1c000));
    m.frame.gpr[R8] = slot + 24;
    m.ram.write(0x1c004, &[0]).unwrap();
    assert_eq!(fw.locate_device_path(&mut m), Ok(MISSING));
    assert_eq!(m.ram.word(slot + 24), Ok(0));
    m.ram.write(0x1c000, &INITRD).unwrap();
    assert_eq!(fw.locate_device_path(&mut m), Ok(0));
    assert_eq!(m.ram.word(slot + 16), Ok(0x1c014));
    assert_eq!(m.ram.word(slot + 24), Ok(h));
    m.frame.gpr = saved;
    m.rip = REMOVE_PROTOCOLS;
    m.frame.gpr[RCX] = h;
    assert_eq!(fw.change_protocols(&mut m), Ok(0));
    assert_eq!(fw.initrd_loader(&mut m), Ok(None));
    assert_eq!(fw.installed(), 0);
}

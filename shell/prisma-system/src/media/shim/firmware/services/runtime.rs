//! Physical-to-virtual transition for the firmware owned by one Linux guest.
use super::super::{seal, RUNTIME, TABLE};
use super::*;
use crate::events::canonical;

pub(crate) const SET_VIRTUAL_MAP: u64 = 0x164c0;
pub(crate) const RT_UNSUPPORTED: u64 = 0x164d0;
const NO_MAPPING: u64 = (1 << 63) | 17;
const PAGE: u64 = 4096;
const CODE: u64 = HANDLE_PROTOCOL;
const STRIDE: usize = 48;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Range {
    kind: u32,
    start: u64,
    len: u64,
}

fn describe(d: &[u8]) -> Option<Range> {
    let kind = u32::from_le_bytes(d[..4].try_into().ok()?);
    let start = u64::from_le_bytes(d[8..16].try_into().ok()?);
    let len = u64::from_le_bytes(d[24..32].try_into().ok()?).checked_mul(PAGE)?;
    start.checked_add(len)?;
    (len != 0 && start.is_multiple_of(PAGE)).then_some(Range { kind, start, len })
}

pub(crate) struct Runtime {
    services: Services<'static>,
    required: Vec<Range>,
    virtual_code: Option<u64>,
}

impl Services<'_> {
    // Discard all borrowed media, open protocols and boot-only bookkeeping.
    pub(crate) fn into_runtime(self, m: &Machine) -> std::io::Result<Box<Runtime>> {
        if !self.exited {
            return Err(std::io::Error::other("EFI boot services still active"));
        }
        let required = self
            .memory
            .descriptors(m.ram.len() as u64)
            .as_chunks::<STRIDE>()
            .0
            .iter()
            .filter(|d| d[39] & 0x80 != 0)
            .filter_map(|d| describe(d))
            .collect();
        Ok(Box::new(Runtime {
            services: Services {
                variables: self.variables,
                store: self.store,
                exited: true,
                ..Default::default()
            },
            required,
            virtual_code: None,
        }))
    }
}

impl Runtime {
    pub(crate) fn owns(&self, rip: u64) -> bool {
        rip & !(PAGE - 1) == self.virtual_code.unwrap_or(CODE) || rip == SET_VIRTUAL_MAP
    }

    pub(crate) fn dispatch(&mut self, m: &mut Machine) -> Result<()> {
        let addr = m.fetch_address(m.rip)?;
        if addr & !(PAGE - 1) != CODE || m.ram.read::<1>(addr)? != [0xc3] {
            return Err(Error::Unsupported);
        }
        m.frame.gpr[RAX] = match addr {
            SET_VIRTUAL_MAP if m.rip == SET_VIRTUAL_MAP => self.convert(m)?,
            RT_UNSUPPORTED => UNSUPPORTED,
            GET_VARIABLE => self.services.variable(m)?,
            QUERY_INFO if m.frame.gpr[RCX] & 4 != 0 => self.services.query_info(m)?,
            QUERY_INFO => INVALID,
            // This lab only permits updates to nonvolatile runtime shim records.
            SET_VARIABLE if m.frame.gpr[R8] == 7 => self.services.set_variable(m)?,
            SET_VARIABLE => WRITE_PROTECTED,
            _ => return Err(Error::Unsupported),
        };
        Ok(())
    }

    fn convert(&mut self, m: &mut Machine) -> Result<u64> {
        if self.virtual_code.is_some() {
            return Ok(UNSUPPORTED);
        }
        let size = m.frame.gpr[RCX];
        let stride = m.frame.gpr[RDX];
        let ptr = m.frame.gpr[R9];
        if stride != STRIDE as u64
            || m.frame.gpr[R8] as u32 != 1
            || ptr == 0
            || !size.is_multiple_of(stride)
            || size / stride > 4096
            || ptr.checked_add(size).is_none()
        {
            return Ok(INVALID);
        }
        let mut mappings = Vec::new();
        for index in 0..size / stride {
            let d = m.load::<STRIDE>(ptr + index * stride, 0)?;
            // Linux may include non-runtime boot data with its virtual map.
            if d[39] & 0x80 == 0 {
                continue;
            }
            let Some(region) = describe(&d) else {
                return Ok(INVALID);
            };
            let va = u64::from_le_bytes(d[16..24].try_into().unwrap());
            if va == 0 {
                return Ok(NO_MAPPING);
            }
            if !va.is_multiple_of(PAGE)
                || canonical(va).is_err()
                || va
                    .checked_add(region.len - 1)
                    .is_none_or(|last| canonical(last).is_err())
            {
                return Ok(INVALID);
            }
            if !self.required.contains(&region) {
                return Ok(MISSING);
            }
            if mappings.iter().any(|&(r, v): &(Range, u64)| {
                r == region || (va <= v + (r.len - 1) && v <= va + (region.len - 1))
            }) {
                return Ok(INVALID);
            }
            mappings.push((region, va));
        }
        if mappings.len() != self.required.len() {
            return Ok(NO_MAPPING);
        }
        let resolve = |p: u64| {
            mappings.iter().find_map(|(r, v)| {
                p.checked_sub(r.start)
                    .filter(|&offset| offset < r.len)
                    .map(|offset| v + offset)
            })
        };
        let mut system = m.ram.read::<120>(TABLE)?;
        let mut rt = m.ram.read::<136>(RUNTIME)?;
        let Some(code) = resolve(CODE) else {
            return Ok(NO_MAPPING);
        };
        // Prepare both headers before committing either table. SetVirtualAddressMap
        // and ConvertPointer remain physical-only services.
        for (table, offsets) in [
            (&mut system[..], &[24usize, 88, 112][..]),
            (
                &mut rt[..],
                &[24usize, 32, 40, 48, 72, 80, 88, 96, 104, 112, 120, 128][..],
            ),
        ] {
            for &at in offsets {
                let slot = &mut table[at..at + 8];
                let p = u64::from_le_bytes(slot[..].try_into().unwrap());
                if p != 0 {
                    let Some(v) = resolve(p) else {
                        return Ok(NO_MAPPING);
                    };
                    slot.copy_from_slice(&v.to_le_bytes());
                }
            }
        }
        seal(&mut rt, b"RUNTSERV");
        seal(&mut system, b"IBI SYST");
        m.ram.write(RUNTIME, &rt)?;
        m.ram.write(TABLE, &system)?;
        self.virtual_code = Some(code);
        Ok(0)
    }
}

#[test]
fn efi_virtual_map_is_atomic_single_use_and_retains_runtime_calls() {
    use super::super::crc32;
    let mut m = Machine::try_new(8 << 20).unwrap();
    m.identity64().unwrap();
    super::super::install(&mut m, 0x200000, 0xde000).unwrap();
    let mut fw = Services::new();
    assert!(Services::new().into_runtime(&m).is_err());
    fw.exited = true;
    let mut rt = fw.into_runtime(&m).unwrap();
    let delta = 2u64 << 20;
    let map = 0x40000;
    m.ram.write(0x3008, &0x83u64.to_le_bytes()).unwrap();
    m.rip = SET_VIRTUAL_MAP;
    m.frame.gpr[RDX] = 48;
    m.frame.gpr[R8] = 1;
    m.frame.gpr[R9] = map;
    let before = m.ram.read::<136>(RUNTIME).unwrap();
    let mut data = Vec::new();
    for r in &rt.required {
        let mut d = [0u8; 48];
        d[..4].copy_from_slice(&r.kind.to_le_bytes());
        d[8..16].copy_from_slice(&r.start.to_le_bytes());
        d[16..24].copy_from_slice(&(delta + r.start).to_le_bytes());
        d[24..32].copy_from_slice(&(r.len / PAGE).to_le_bytes());
        d[32..40].copy_from_slice(&((1u64 << 63) | 8).to_le_bytes());
        data.extend_from_slice(&d);
    }
    m.ram.write(map, &data).unwrap();
    m.frame.gpr[RCX] = data.len() as u64 - 48;
    assert_eq!(rt.convert(&mut m), Ok(NO_MAPPING));
    m.frame.gpr[RCX] += 48;
    m.ram.write(map + 16, &[1]).unwrap();
    assert_eq!(rt.convert(&mut m), Ok(INVALID));
    m.ram
        .write(map + 16, &(CODE + delta).to_le_bytes())
        .unwrap();
    assert_eq!(rt.convert(&mut m), Ok(INVALID));
    assert_eq!(m.ram.read::<136>(RUNTIME), Ok(before));
    assert_eq!(m.ram.word(TABLE + 88), Ok(RUNTIME));
    m.ram.write(map, &data).unwrap();
    rt.dispatch(&mut m).unwrap();
    assert_eq!(m.frame.gpr[RAX], 0);
    assert_eq!(m.ram.word(TABLE + 88), Ok(RUNTIME + delta));
    assert_eq!(m.ram.word(RUNTIME + 56), Ok(SET_VIRTUAL_MAP));
    assert_eq!(m.ram.word(RUNTIME + 72), Ok(GET_VARIABLE + delta));
    for (at, len) in [(TABLE, 120), (RUNTIME, 136)] {
        let mut bytes = m.ram.region(at, len).unwrap().to_vec();
        let hash = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        bytes[16..20].fill(0);
        assert_eq!(crc32(&bytes), hash);
    }
    assert_eq!(rt.convert(&mut m), Ok(UNSUPPORTED));
    assert!(!rt.owns(GET_VARIABLE));
    m.rip = GET_VARIABLE + delta;
    assert!(rt.owns(m.rip));
    m.frame.gpr[RCX] = 0;
    rt.dispatch(&mut m).unwrap();
    assert_eq!(m.frame.gpr[RAX], INVALID);
    m.ram.write(0x3008, &(delta | 0x83).to_le_bytes()).unwrap();
    m.control.paging.flush();
    m.ram.write(GET_VARIABLE + delta, &[0xc3]).unwrap();
    assert_eq!(rt.dispatch(&mut m), Err(Error::Unsupported));
}

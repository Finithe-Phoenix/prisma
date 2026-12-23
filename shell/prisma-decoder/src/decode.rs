use prisma_ir::*;

use crate::modrm::{self, ModRm};
use crate::prefixes::{operand_size, PrefixSet, RexPrefix, VexPrefix};
use crate::tables;

/// Result of decoding a single x86 instruction.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    pub stmts: Vec<Stmt>,
    pub bytes_consumed: usize,
}

/// Decode one x86 instruction at `offset`.
pub fn decode_one(bytes: &[u8], offset: usize) -> Result<Decoded, crate::DecodeError> {
    decode_one_at(bytes, offset, 0)
}

/// Decode one x86 instruction at `offset`, using `instruction_guest_pc` for
/// address forms whose semantics depend on the instruction pointer.
pub fn decode_one_at(
    bytes: &[u8],
    offset: usize,
    instruction_guest_pc: u64,
) -> Result<Decoded, crate::DecodeError> {
    let (prefixes, cursor) = crate::prefixes::parse_prefixes(bytes, offset);
    let opcode = *bytes.get(cursor).ok_or(crate::DecodeError::Truncated)?;
    let opcode_guest_pc = instruction_guest_pc.wrapping_add((cursor - offset) as u64);
    let mut stmts = Vec::new();

    if prefixes.vex.is_some() {
        let consumed = decode_vex(&prefixes, opcode, bytes, cursor, &mut stmts)?;
        let total_bytes = cursor - offset + consumed;
        return Ok(Decoded {
            stmts,
            bytes_consumed: total_bytes,
        });
    }

    // Dispatch based on opcode
    let consumed = match tables::classify_one_byte(opcode) {
        tables::OneByteOpcode::MovRmR8 => decode_mov_rm_r_with_size(
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::MovRmR => {
            decode_mov_rm_r(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::MovR8Rm => decode_mov_r_rm_with_size(
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::MovRRm => {
            decode_mov_r_rm(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::PopRm => decode_pop_rm(&prefixes, bytes, cursor, &mut stmts)?,
        tables::OneByteOpcode::Lea => {
            decode_lea(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::MovMoffsToAcc => {
            decode_mov_moffs(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::MovAccToMoffs => {
            decode_mov_moffs(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::Movsb => decode_movs(
            &prefixes,
            opcode,
            instruction_guest_pc,
            cursor - offset + 1,
            &mut stmts,
        )?,
        tables::OneByteOpcode::Cmpsb => decode_cmps(&prefixes, opcode, &mut stmts)?,
        tables::OneByteOpcode::Stosb => decode_stos(
            &prefixes,
            opcode,
            instruction_guest_pc,
            cursor - offset + 1,
            &mut stmts,
        )?,
        tables::OneByteOpcode::Lodsb => decode_lods(&prefixes, opcode, &mut stmts)?,
        tables::OneByteOpcode::Scasb => decode_scas(&prefixes, opcode, &mut stmts)?,
        tables::OneByteOpcode::MovR8I8 => {
            decode_mov_r8_i8(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::MovRI => {
            decode_mov_ri(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::AddRmR8 => decode_binop_rm_r_with_size(
            BinOpKind::Add,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::AddRmR => decode_binop_rm_r(
            BinOpKind::Add,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AdcRmR => decode_adc_sbb_rm_r(
            false,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            operand_size(&prefixes, true),
            &mut stmts,
        )?,
        tables::OneByteOpcode::AdcRmR8 => decode_adc_sbb_rm_r(
            false,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            OpSize::I8,
            &mut stmts,
        )?,
        tables::OneByteOpcode::SbbRmR => decode_adc_sbb_rm_r(
            true,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            operand_size(&prefixes, true),
            &mut stmts,
        )?,
        tables::OneByteOpcode::SbbRmR8 => decode_adc_sbb_rm_r(
            true,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            OpSize::I8,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AdcRRm => decode_adc_sbb_r_rm(
            false,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            operand_size(&prefixes, true),
            &mut stmts,
        )?,
        tables::OneByteOpcode::AdcR8Rm => decode_adc_sbb_r_rm(
            false,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            OpSize::I8,
            &mut stmts,
        )?,
        tables::OneByteOpcode::SbbRRm => decode_adc_sbb_r_rm(
            true,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            operand_size(&prefixes, true),
            &mut stmts,
        )?,
        tables::OneByteOpcode::SbbR8Rm => decode_adc_sbb_r_rm(
            true,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            OpSize::I8,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AddR8Rm => decode_binop_r_rm_with_size(
            BinOpKind::Add,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::AddRRm => decode_binop_r_rm(
            BinOpKind::Add,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AccImm => {
            decode_acc_imm(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::AluRmImm => decode_alu_rm_imm(
            &prefixes,
            opcode,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AluRmImm8 => decode_alu_rm_imm(
            &prefixes,
            opcode,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::Group2 => {
            decode_group2(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::SubRmR8 => decode_binop_rm_r_with_size(
            BinOpKind::Sub,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::SubRmR => decode_binop_rm_r(
            BinOpKind::Sub,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::SubR8Rm => decode_binop_r_rm_with_size(
            BinOpKind::Sub,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::SubRRm => decode_binop_r_rm(
            BinOpKind::Sub,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AndRmR8 => decode_binop_rm_r_with_size(
            BinOpKind::And,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::AndRmR => decode_binop_rm_r(
            BinOpKind::And,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::AndR8Rm => decode_binop_r_rm_with_size(
            BinOpKind::And,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::AndRRm => decode_binop_r_rm(
            BinOpKind::And,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::OrRmR8 => decode_binop_rm_r_with_size(
            BinOpKind::Or,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::OrRmR => decode_binop_rm_r(
            BinOpKind::Or,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::OrR8Rm => decode_binop_r_rm_with_size(
            BinOpKind::Or,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::OrRRm => decode_binop_r_rm(
            BinOpKind::Or,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::XorRmR8 => decode_binop_rm_r_with_size(
            BinOpKind::Xor,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::XorRmR => decode_binop_rm_r(
            BinOpKind::Xor,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::XorR8Rm => decode_binop_r_rm_with_size(
            BinOpKind::Xor,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::XorRRm => decode_binop_r_rm(
            BinOpKind::Xor,
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::CmpRmR8
        | tables::OneByteOpcode::CmpR8Rm
        | tables::OneByteOpcode::TestRmR8 => decode_compare_or_test(
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            OpSize::I8,
        )?,
        tables::OneByteOpcode::CmpRmR
        | tables::OneByteOpcode::CmpRRm
        | tables::OneByteOpcode::TestRmR => decode_compare_or_test(
            &prefixes,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
            operand_size(&prefixes, true),
        )?,
        tables::OneByteOpcode::LegacyInvalidTrap => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigill, &mut stmts)?
        }
        tables::OneByteOpcode::LegacyInvalidImm8 => {
            decode_legacy_invalid_imm8(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::Movsxd => {
            decode_movsxd(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::ImulRmImm => {
            decode_imul_imm(&prefixes, 0x69, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::ImulRmImm8 => {
            decode_imul_imm(&prefixes, 0x6B, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::MovRmImm => {
            if prefixes.segment.is_some() {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_mov_rm_imm(
                &prefixes,
                opcode,
                bytes,
                cursor,
                opcode_guest_pc,
                &mut stmts,
            )?
        }
        tables::OneByteOpcode::CallRel32 => {
            if prefixes.rex.present || prefixes.lock || prefixes.segment.is_some() {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            if prefixes.operand_override {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_call_rel32(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::JumpRel8 => {
            if prefixes.rex.present || prefixes.lock || prefixes.segment.is_some() {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            if prefixes.operand_override {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_jump_rel8(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::JrcxzRel8 => {
            decode_jrcxz_rel8(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::LoopRel8 => {
            decode_loop_rel8(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::IoTrapImm8 => {
            decode_io_trap_imm8(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::JumpRel32 => {
            if prefixes.rex.present || prefixes.lock || prefixes.segment.is_some() {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            if prefixes.operand_override {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_jump_rel32(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::IoTrapDx => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigill, &mut stmts)?
        }
        tables::OneByteOpcode::Pushfq => {
            // C++ rejects the 0x66 override, F3, and any REX for 9C/9D.
            if prefixes.operand_override || prefixes.rep == Some(0xF3) || prefixes.rex.present {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_pushfq(&mut stmts)
        }
        tables::OneByteOpcode::Popfq => {
            if prefixes.operand_override || prefixes.rep == Some(0xF3) || prefixes.rex.present {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_popfq(&mut stmts)
        }
        tables::OneByteOpcode::Sahf => {
            if prefixes.rex.present
                || prefixes.lock
                || prefixes.segment.is_some()
                || prefixes.rep.is_some()
                || prefixes.operand_override
                || prefixes.addr_override
            {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_sahf(&mut stmts)
        }
        tables::OneByteOpcode::Lahf => {
            if prefixes.rex.present
                || prefixes.lock
                || prefixes.segment.is_some()
                || prefixes.rep.is_some()
                || prefixes.operand_override
                || prefixes.addr_override
            {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_lahf(&mut stmts)
        }
        // REX.B changes the implicit other register from RAX to R8.
        tables::OneByteOpcode::Nop if prefixes.rex.b => {
            if prefixes.lock || prefixes.rep.is_some() {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_xchg_acc(&prefixes, opcode, &mut stmts)
        }
        tables::OneByteOpcode::Nop => {
            if prefixes.rep == Some(0xF3)
                && !prefixes.rex.present
                && !prefixes.lock
                && prefixes.segment.is_none()
                && !prefixes.operand_override
                && !prefixes.addr_override
            {
                1
            } else if prefixes.rep.is_some() || prefixes.rex.w {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            } else {
                1
            }
        }
        tables::OneByteOpcode::Fwait => {
            if prefixes.rex.present
                || prefixes.lock
                || prefixes.segment.is_some()
                || prefixes.rep.is_some()
                || prefixes.operand_override
                || prefixes.addr_override
            {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            1
        }
        tables::OneByteOpcode::Cld => {
            if prefixes.rex.present
                || prefixes.lock
                || prefixes.segment.is_some()
                || prefixes.rep.is_some()
                || prefixes.operand_override
                || prefixes.addr_override
            {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            1
        }
        tables::OneByteOpcode::XchgAcc => decode_xchg_acc(&prefixes, opcode, &mut stmts),
        tables::OneByteOpcode::SignExtendAcc => decode_sign_extend_acc(&prefixes, &mut stmts),
        tables::OneByteOpcode::SignExtendAccToDx => {
            decode_sign_extend_acc_to_dx(&prefixes, &mut stmts)
        }
        tables::OneByteOpcode::Xlat => decode_xlat(&prefixes, &mut stmts)?,
        tables::OneByteOpcode::X87D9 => decode_x87_d9(&prefixes, opcode, bytes, cursor)?,
        tables::OneByteOpcode::X87DB => decode_x87_db(&prefixes, opcode, bytes, cursor)?,
        tables::OneByteOpcode::CondJumpRel8 => {
            if prefixes.rex.present || prefixes.operand_override {
                return Err(crate::DecodeError::UnsupportedOpcode(opcode));
            }
            decode_cond_jump_rel8(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::Xchg => decode_xchg(
            &prefixes,
            opcode,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::Ret => decode_ret(&prefixes, bytes, cursor, &mut stmts)?,
        tables::OneByteOpcode::RetImm16 => decode_ret_imm16(&prefixes, bytes, cursor, &mut stmts)?,
        tables::OneByteOpcode::IretTrap => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigill, &mut stmts)?
        }
        tables::OneByteOpcode::Enter => decode_enter(&prefixes, bytes, cursor, &mut stmts)?,
        tables::OneByteOpcode::Leave => decode_leave(&prefixes, &mut stmts)?,
        tables::OneByteOpcode::Int3 => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigtrap, &mut stmts)?
        }
        tables::OneByteOpcode::IntImm8 => {
            decode_int_imm8(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::Group3 => decode_group3(
            &prefixes,
            opcode,
            bytes,
            cursor,
            opcode_guest_pc,
            &mut stmts,
        )?,
        tables::OneByteOpcode::Group4 => {
            decode_group4(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::Group5 => {
            decode_group5(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::PushReg => decode_push_r(&prefixes, opcode, &mut stmts),
        tables::OneByteOpcode::PushImm => {
            decode_push_imm(&prefixes, opcode, bytes, cursor, &mut stmts)?
        }
        tables::OneByteOpcode::PopReg => decode_pop_r(&prefixes, opcode, &mut stmts),
        tables::OneByteOpcode::Icebp => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigtrap, &mut stmts)?
        }
        tables::OneByteOpcode::Hlt => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigill, &mut stmts)?
        }
        tables::OneByteOpcode::PrivilegedTrap => {
            decode_one_byte_trap(&prefixes, opcode, TrapKind::Sigill, &mut stmts)?
        }
        tables::OneByteOpcode::TwoBytePrefix => {
            decode_two_byte(&prefixes, bytes, cursor, opcode_guest_pc, &mut stmts)?
        }
        tables::OneByteOpcode::Unsupported => {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode))
        }
    };

    let total_bytes = cursor - offset + consumed;
    Ok(Decoded {
        stmts,
        bytes_consumed: total_bytes,
    })
}

// ---------------------------------------------------------------------------
// Two-byte opcodes (0F xx)
// ---------------------------------------------------------------------------

fn decode_vex(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let vex = prefixes.vex.ok_or(crate::DecodeError::InvalidVex)?;
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    match (vex.mmmm, opcode) {
        (2, 0x13) => decode_vex_vcvtph2ps(prefixes, vex, bytes, cursor, stmts),
        (2, 0xF2) => decode_vex_bmi1_andn(prefixes, vex, bytes, cursor, stmts),
        (2, 0xF3) => decode_vex_bmi1_bls_group(prefixes, vex, bytes, cursor, stmts),
        (2, 0xF7) => decode_vex_bmi1_bextr(prefixes, vex, bytes, cursor, stmts),
        (3, 0x1D) => decode_vex_vcvtps2ph(prefixes, vex, bytes, cursor, stmts),
        _ => Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    }
}

fn require_vex_lz_np(vex: VexPrefix, opcode: u8) -> Result<(), crate::DecodeError> {
    if vex.l || vex.pp != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    Ok(())
}

fn vex_rex(vex: VexPrefix) -> RexPrefix {
    RexPrefix {
        present: true,
        w: vex.w,
        r: vex.r,
        x: vex.x,
        b: vex.b,
    }
}

fn vex_effective_prefixes(prefixes: &PrefixSet, vex: VexPrefix) -> PrefixSet {
    let mut effective = prefixes.clone();
    effective.rex = vex_rex(vex);
    effective
}

fn map_vex_reg(idx: u8) -> Gpr {
    map_reg(
        idx & 0x7,
        &RexPrefix {
            b: idx & 0x8 != 0,
            ..Default::default()
        },
        false,
    )
}

fn vex_operand_size(vex: VexPrefix) -> OpSize {
    if vex.w {
        OpSize::I64
    } else {
        OpSize::I32
    }
}

fn load_vex_rm(
    prefixes: &PrefixSet,
    vex: VexPrefix,
    bytes: &[u8],
    cursor: usize,
    modrm: ModRm,
    size: OpSize,
    stmts: &mut Vec<Stmt>,
) -> Result<(Ref, usize), crate::DecodeError> {
    let effective = vex_effective_prefixes(prefixes, vex);
    if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &effective.rex, false);
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        Ok((src, 1))
    } else {
        let (addr, used) = emit_addr_with_size(modrm, &effective, bytes, cursor + 1, stmts)?;
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(src), Op::LoadMem(LoadMem { addr, size })));
        Ok((src, used))
    }
}

fn decode_vex_vcvtph2ps(
    prefixes: &PrefixSet,
    vex: VexPrefix,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let opcode = bytes[cursor];
    // vvvv is stored decoded (wire-inverted), so the reserved wire value
    // 1111 arrives here as 0.
    if vex.pp != 1 || vex.w || vex.l || vex.vvvv != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let effective = vex_effective_prefixes(prefixes, vex);
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let dst_xmm = map_xmm_index(modrm.reg, &effective.rex, true);

    let src = if modrm.mod_ == 3 {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &effective.rex, false),
            }),
        ));
        r
    } else {
        let (addr, addr_used) = emit_addr_with_size(modrm, &effective, bytes, cursor + 1, stmts)?;
        debug_assert_eq!(addr_used, used);
        let bits = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(bits),
            Op::LoadMem(LoadMem {
                addr,
                size: OpSize::I64,
            }),
        ));
        let vec = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(vec),
            Op::XmmFromGpr(XmmFromGpr {
                value: bits,
                size: OpSize::I64,
            }),
        ));
        vec
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecF16Cvt(VecF16Cvt {
            kind: VecF16CvtKind::PhToPs,
            src,
            rounding: 0,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));
    Ok(1 + used)
}

fn decode_vex_vcvtps2ph(
    prefixes: &PrefixSet,
    vex: VexPrefix,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let opcode = bytes[cursor];
    // vvvv is stored decoded (wire-inverted), so the reserved wire value
    // 1111 arrives here as 0.
    if vex.pp != 1 || vex.w || vex.l || vex.vvvv != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let effective = vex_effective_prefixes(prefixes, vex);
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm8 = read_imm(bytes, cursor + 1 + used, 1)? as u8;

    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadVecReg(LoadVecReg {
            xmm_index: map_xmm_index(modrm.reg, &effective.rex, true),
        }),
    ));

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecF16Cvt(VecF16Cvt {
            kind: VecF16CvtKind::PsToPh,
            src,
            rounding: imm8,
        }),
    ));

    if modrm.mod_ == 3 {
        stmts.push(Stmt::new(
            None,
            Op::StoreVecReg(StoreVecReg {
                xmm_index: map_xmm_index(modrm.rm, &effective.rex, false),
                value: result,
            }),
        ));
    } else {
        let (addr, addr_used) = emit_addr_with_size(modrm, &effective, bytes, cursor + 1, stmts)?;
        debug_assert_eq!(addr_used, used);
        let bits = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(bits),
            Op::GprFromXmm(GprFromXmm {
                value: result,
                size: OpSize::I64,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: bits,
                size: OpSize::I64,
            }),
        ));
    }

    Ok(1 + used + 1)
}

fn push_preserved_flag_ref(stmts: &mut Vec<Stmt>, shift: u64) -> Ref {
    let rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(rflags), Op::LoadRflags(LoadRflags)));
    push_shifted_bit_ref(stmts, rflags, shift, OpSize::I64)
}

fn push_result_flag_bits(
    stmts: &mut Vec<Stmt>,
    result: Ref,
    size: OpSize,
    cf: Ref,
    preserve_sf: bool,
) {
    let zero = push_constant_ref(stmts, 0, size);
    let zf = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zf),
        Op::Compare(Compare {
            cc: CondCode::Eq,
            lhs: result,
            rhs: zero,
            size,
        }),
    ));
    let sf = if preserve_sf {
        push_preserved_flag_ref(stmts, 7)
    } else {
        push_shifted_bit_ref(stmts, result, u64::from(size.bit_width() - 1), size)
    };
    let of = push_constant_ref(stmts, 0, OpSize::I64);
    stmts.push(Stmt::new(None, Op::StoreCarry(StoreCarry { value: cf })));
    stmts.push(Stmt::new(
        None,
        Op::StoreRflagsFromBits(StoreRflagsFromBits {
            pf: None,
            af: None,
            zf,
            sf,
            of,
        }),
    ));
}

fn decode_vex_bmi1_andn(
    prefixes: &PrefixSet,
    vex: VexPrefix,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    require_vex_lz_np(vex, bytes[cursor])?;
    let size = vex_operand_size(vex);
    let effective = vex_effective_prefixes(prefixes, vex);
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &effective.rex, true);
    let src1_reg = map_vex_reg(vex.vvvv);
    let (src2, used) = load_vex_rm(prefixes, vex, bytes, cursor, modrm, size, stmts)?;

    let src1 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src1),
        Op::LoadReg(LoadReg {
            reg: src1_reg,
            size,
        }),
    ));
    let all_ones = push_constant_ref(stmts, size.mask(), size);
    let not_src1 = push_binop_ref(stmts, BinOpKind::Xor, src1, all_ones, size);
    let result = push_binop_ref(stmts, BinOpKind::And, not_src1, src2, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));

    let cf = push_constant_ref(stmts, 0, size);
    push_result_flag_bits(stmts, result, size, cf, false);
    Ok(1 + used)
}

fn decode_vex_bmi1_bls_group(
    prefixes: &PrefixSet,
    vex: VexPrefix,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    require_vex_lz_np(vex, bytes[cursor])?;
    let size = vex_operand_size(vex);
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if !matches!(modrm.reg, 1..=3) {
        return Err(crate::DecodeError::UnsupportedOpcode(0xF3));
    }

    let dst_reg = map_vex_reg(vex.vvvv);
    let (src, used) = load_vex_rm(prefixes, vex, bytes, cursor, modrm, size, stmts)?;
    let zero = push_constant_ref(stmts, 0, size);
    let one = push_constant_ref(stmts, 1, size);

    let (result, cf) = match modrm.reg {
        1 => {
            let minus_one = push_binop_ref(stmts, BinOpKind::Sub, src, one, size);
            let result = push_binop_ref(stmts, BinOpKind::And, src, minus_one, size);
            let cf = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(cf),
                Op::Compare(Compare {
                    cc: CondCode::Eq,
                    lhs: src,
                    rhs: zero,
                    size,
                }),
            ));
            (result, cf)
        }
        2 => {
            let minus_one = push_binop_ref(stmts, BinOpKind::Sub, src, one, size);
            let result = push_binop_ref(stmts, BinOpKind::Xor, src, minus_one, size);
            let cf = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(cf),
                Op::Compare(Compare {
                    cc: CondCode::Eq,
                    lhs: src,
                    rhs: zero,
                    size,
                }),
            ));
            (result, cf)
        }
        3 => {
            let negated = push_binop_ref(stmts, BinOpKind::Sub, zero, src, size);
            let result = push_binop_ref(stmts, BinOpKind::And, src, negated, size);
            let cf = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(cf),
                Op::Compare(Compare {
                    cc: CondCode::Ne,
                    lhs: src,
                    rhs: zero,
                    size,
                }),
            ));
            (result, cf)
        }
        _ => unreachable!(),
    };

    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    push_result_flag_bits(stmts, result, size, cf, false);
    Ok(1 + used)
}

fn decode_vex_bmi1_bextr(
    prefixes: &PrefixSet,
    vex: VexPrefix,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    require_vex_lz_np(vex, bytes[cursor])?;
    let size = vex_operand_size(vex);
    let effective = vex_effective_prefixes(prefixes, vex);
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &effective.rex, true);
    let control_reg = map_vex_reg(vex.vvvv);
    let (src, used) = load_vex_rm(prefixes, vex, bytes, cursor, modrm, size, stmts)?;

    let control = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(control),
        Op::LoadReg(LoadReg {
            reg: control_reg,
            size,
        }),
    ));
    let low_byte_mask = push_constant_ref(stmts, 0xff, size);
    let start = push_binop_ref(stmts, BinOpKind::And, control, low_byte_mask, size);
    let eight = push_constant_ref(stmts, 8, size);
    let len_shifted = push_binop_ref(stmts, BinOpKind::Shr, control, eight, size);
    let len = push_binop_ref(stmts, BinOpKind::And, len_shifted, low_byte_mask, size);

    let shifted = push_binop_ref(stmts, BinOpKind::Shr, src, start, size);
    let one = push_constant_ref(stmts, 1, size);
    let mask_plus_one = push_binop_ref(stmts, BinOpKind::Shl, one, len, size);
    let mask_candidate = push_binop_ref(stmts, BinOpKind::Sub, mask_plus_one, one, size);
    let all_ones = push_constant_ref(stmts, size.mask(), size);
    let width = push_constant_ref(stmts, u64::from(size.bit_width()), size);
    let len_ge_width = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(len_ge_width),
        Op::Compare(Compare {
            cc: CondCode::Uge,
            lhs: len,
            rhs: width,
            size,
        }),
    ));
    let mask = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(mask),
        Op::Select(Select {
            cc: CondCode::Uge,
            true_value: all_ones,
            false_value: mask_candidate,
            size,
        }),
    ));
    let masked = push_binop_ref(stmts, BinOpKind::And, shifted, mask, size);
    let zero = push_constant_ref(stmts, 0, size);
    let start_ge_width = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(start_ge_width),
        Op::Compare(Compare {
            cc: CondCode::Uge,
            lhs: start,
            rhs: width,
            size,
        }),
    ));
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Select(Select {
            cc: CondCode::Uge,
            true_value: zero,
            false_value: masked,
            size,
        }),
    ));

    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    let cf = push_constant_ref(stmts, 0, size);
    push_result_flag_bits(stmts, result, size, cf, true);
    Ok(1 + used)
}

fn decode_two_byte(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let op2 = *bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
    let start = cursor + 1;
    let consumed_after_escape = match tables::classify_two_byte(op2) {
        tables::TwoByteOpcode::DescriptorGroup => {
            decode_descriptor_group(prefixes, op2, bytes, start, stmts)
        }
        tables::TwoByteOpcode::SystemGroup => {
            decode_system_group(prefixes, op2, bytes, start, stmts)
        }
        tables::TwoByteOpcode::SystemTrap => {
            decode_two_byte_trap(prefixes, op2, TrapKind::Sigill, stmts)
        }
        tables::TwoByteOpcode::SystemTrapRm => {
            if op2 == 0x20 || op2 == 0x21 || op2 == 0x22 || op2 == 0x23 {
                decode_two_byte_rm_trap(prefixes, op2, bytes, start, TrapKind::Sigill, stmts)
            } else {
                decode_two_byte_any_rm_trap(prefixes, op2, bytes, start, TrapKind::Sigill, stmts)
            }
        }
        tables::TwoByteOpcode::Syscall => decode_syscall(prefixes, op2, stmts),
        tables::TwoByteOpcode::CacheTrap => decode_cache_trap(prefixes, op2, stmts),
        tables::TwoByteOpcode::Ud2 => decode_ud2(prefixes, op2, stmts),
        tables::TwoByteOpcode::Prefetch => decode_prefetch(op2, bytes, start),
        tables::TwoByteOpcode::Prefetchw => decode_prefetchw(op2, bytes, start),
        tables::TwoByteOpcode::MmxStateNoop => decode_mmx_state_noop(prefixes, op2),
        tables::TwoByteOpcode::MovVecLoad => {
            decode_mov_vec(prefixes, op2, bytes, start, opcode_guest_pc, false, stmts)
        }
        tables::TwoByteOpcode::MovVecStore if op2 == 0x11 && prefixes.rep.is_some() => {
            decode_mov_scalar_memory(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovVecStore => {
            decode_mov_vec(prefixes, op2, bytes, start, opcode_guest_pc, true, stmts)
        }
        tables::TwoByteOpcode::MovGprToXmm => {
            decode_mov_gpr_to_xmm(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Pshufd => {
            decode_pshufd(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::ShiftDImm => decode_shift_d_imm(prefixes, op2, bytes, start, stmts),
        tables::TwoByteOpcode::Punpck => {
            decode_punpck(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::VecCmp => {
            decode_vec_cmp(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Pmovmskb => decode_pmovmskb(prefixes, op2, bytes, start, stmts),
        tables::TwoByteOpcode::Paddd
        | tables::TwoByteOpcode::PackedArithmetic
        | tables::TwoByteOpcode::Shuffle2Src => {
            decode_packed_binary(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovXmmToGpr if prefixes.rep == Some(0xf3) => {
            decode_xmm_half(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovHigh if !prefixes.operand_override => {
            decode_xmm_half(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovLowPd | tables::TwoByteOpcode::MovHigh => {
            decode_mov_lane_half(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovXmmToGpr => {
            decode_mov_xmm_to_gpr(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovqStore => {
            decode_movq_store(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::XorPs | tables::TwoByteOpcode::PackedLogic => {
            decode_vec_logic(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::ScalarFpBin | tables::TwoByteOpcode::ScalarFpCompare => {
            decode_scalar_fp_bin(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Psubb
        | tables::TwoByteOpcode::Paddb
        | tables::TwoByteOpcode::Pminub
        | tables::TwoByteOpcode::Pmaxub
        | tables::TwoByteOpcode::Pxor
        | tables::TwoByteOpcode::Pand
        | tables::TwoByteOpcode::Pandn
        | tables::TwoByteOpcode::Por => {
            decode_vec_logic(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovScalarLoad => {
            if prefixes.rep.is_none() {
                decode_mov_vec(prefixes, op2, bytes, start, opcode_guest_pc, false, stmts)
            } else {
                decode_mov_scalar_memory(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
            }
        }
        tables::TwoByteOpcode::Ucomi => {
            decode_ucomi(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Cvtsi2sd => {
            decode_cvtsi2sd(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Cvttsd2si => {
            decode_cvttsd2si(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Endbr => decode_endbr(prefixes, op2, bytes, start),
        tables::TwoByteOpcode::NopRm => decode_nop_rm(op2, bytes, start),
        tables::TwoByteOpcode::Rdtsc => decode_rdtsc(prefixes, op2, stmts),
        tables::TwoByteOpcode::Cmov => {
            decode_cmov(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::MovzxI8 => {
            decode_movzx(prefixes, bytes, start, opcode_guest_pc, stmts, OpSize::I8)
        }
        tables::TwoByteOpcode::MovzxI16 => {
            decode_movzx(prefixes, bytes, start, opcode_guest_pc, stmts, OpSize::I16)
        }
        tables::TwoByteOpcode::UndefinedRm => {
            decode_two_byte_any_rm_trap(prefixes, op2, bytes, start, TrapKind::Sigill, stmts)
        }
        tables::TwoByteOpcode::ImulRm => decode_binop_r_rm(
            BinOpKind::Mul,
            prefixes,
            bytes,
            start,
            opcode_guest_pc.wrapping_add(1),
            stmts,
        ),
        tables::TwoByteOpcode::MovsxI8 => {
            decode_movsx(prefixes, bytes, start, opcode_guest_pc, stmts, OpSize::I8)
        }
        tables::TwoByteOpcode::MovsxI16 => {
            decode_movsx(prefixes, bytes, start, opcode_guest_pc, stmts, OpSize::I16)
        }
        tables::TwoByteOpcode::Popcnt => {
            if prefixes.rep == Some(0xF3) {
                decode_popcnt(prefixes, bytes, start, stmts)
            } else {
                Err(crate::DecodeError::UnsupportedOpcode(op2))
            }
        }
        tables::TwoByteOpcode::Fence => decode_fence(prefixes, op2, bytes, start, stmts),
        tables::TwoByteOpcode::Xadd => {
            decode_xadd(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Movnti => decode_movnti(prefixes, op2, bytes, start, stmts),
        tables::TwoByteOpcode::Lzcnt => {
            if prefixes.rep == Some(0xF3) {
                decode_lzcnt(prefixes, bytes, start, stmts)
            } else {
                // Bare 0F BD is BSR (F3 makes it LZCNT).
                decode_bsf_bsr(prefixes, op2, bytes, start, true, stmts)
            }
        }
        tables::TwoByteOpcode::Tzcnt => {
            if prefixes.rep == Some(0xF3) {
                decode_tzcnt(prefixes, bytes, start, stmts)
            } else {
                // Bare 0F BC is BSF (F3 makes it TZCNT).
                decode_bsf_bsr(prefixes, op2, bytes, start, false, stmts)
            }
        }
        tables::TwoByteOpcode::DoubleShiftImm => {
            decode_double_shift_imm(prefixes, op2, bytes, start, stmts)
        }
        tables::TwoByteOpcode::BtRmReg => decode_bt_rm_reg(prefixes, op2, bytes, start, stmts),
        tables::TwoByteOpcode::BtGroup => {
            decode_bt_group_imm8(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Bswap => decode_bswap(prefixes, op2, stmts),
        tables::TwoByteOpcode::Cmpxchg => {
            decode_cmpxchg(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Cmpxchg8b16b => {
            decode_cmpxchg8b16b(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::ThreeByte0F38 => {
            decode_three_byte_0f38(prefixes, bytes, start, stmts)
        }
        tables::TwoByteOpcode::ThreeByte0F3A => {
            decode_three_byte_0f3a(prefixes, bytes, start, stmts)
        }
        tables::TwoByteOpcode::CondJumpRel32 => {
            if prefixes.rex.present || prefixes.rep == Some(0xF3) || prefixes.operand_override {
                Err(crate::DecodeError::UnsupportedOpcode(op2))
            } else {
                decode_cond_jump_rel32(op2, bytes, cursor, opcode_guest_pc, stmts)
            }
        }
        tables::TwoByteOpcode::Setcc => {
            decode_setcc(prefixes, op2, bytes, start, opcode_guest_pc, stmts)
        }
        tables::TwoByteOpcode::Cpuid => decode_cpuid(prefixes, op2, stmts),
        tables::TwoByteOpcode::Unsupported => Err(crate::DecodeError::UnsupportedOpcode(op2)),
    }?;
    Ok(1 + consumed_after_escape)
}

fn decode_mov_vec(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    store: bool,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let valid_prefix = match opcode {
        0x10 | 0x11 | 0x28 | 0x29 => prefixes.rep.is_none(),
        0xe7 => store && prefixes.operand_override && prefixes.rep.is_none(),
        0x6f | 0x7f => {
            (prefixes.operand_override && prefixes.rep.is_none())
                || (!prefixes.operand_override && prefixes.rep == Some(0xF3))
        }
        _ => false,
    };
    if !valid_prefix
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    // MOVNTDQ has a memory-only destination. Ordinary StoreVec preserves
    // its architectural bytes without requesting a host cache policy.
    if opcode == 0xe7 && modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let reg_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);

    if store {
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(value),
            Op::LoadVecReg(LoadVecReg { xmm_index: reg_xmm }),
        ));
        if modrm.mod_ == 3 {
            stmts.push(Stmt::new(
                None,
                Op::StoreVecReg(StoreVecReg {
                    xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
                    value,
                }),
            ));
        } else {
            let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
            let (addr, actual_used) =
                emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
            debug_assert_eq!(actual_used, used);
            stmts.push(Stmt::new(None, Op::StoreVec(StoreVec { addr, value })));
        }
    } else {
        let value = if modrm.mod_ == 3 {
            let value = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(value),
                Op::LoadVecReg(LoadVecReg {
                    xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
                }),
            ));
            value
        } else {
            let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
            let (addr, actual_used) =
                emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
            debug_assert_eq!(actual_used, used);
            let value = alloc_ref(stmts);
            stmts.push(Stmt::new(Some(value), Op::LoadVec(LoadVec { addr })));
            value
        };
        stmts.push(Stmt::new(
            None,
            Op::StoreVecReg(StoreVecReg {
                xmm_index: reg_xmm,
                value,
            }),
        ));
    }

    Ok(1 + used)
}

fn decode_cvtsi2sd(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !matches!(prefixes.rep, Some(0xF2 | 0xF3))
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let precision = if prefixes.rep == Some(0xf3) {
        FpSize::F32
    } else {
        FpSize::F64
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let int_size = if prefixes.rex.w {
        OpSize::I64
    } else {
        OpSize::I32
    };
    let value = if modrm.mod_ == 3 {
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(value),
            Op::LoadReg(LoadReg {
                reg: map_reg(modrm.rm, &prefixes.rex, false),
                size: int_size,
            }),
        ));
        value
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(value),
            Op::LoadMem(LoadMem {
                addr,
                size: int_size,
            }),
        ));
        value
    };
    let converted = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(converted),
        Op::IntToFpScalar(IntToFpScalar {
            value,
            int_size,
            fp_size: precision,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
            value: converted,
        }),
    ));
    Ok(1 + used)
}

fn decode_cvttsd2si(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !matches!(prefixes.rep, Some(0xF2 | 0xF3))
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let precision = if prefixes.rep == Some(0xf3) {
        FpSize::F32
    } else {
        FpSize::F64
    };
    let width = if precision == FpSize::F32 {
        OpSize::I32
    } else {
        OpSize::I64
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let src = if modrm.mod_ == 3 {
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        src
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let scalar = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(scalar),
            Op::LoadMem(LoadMem { addr, size: width }),
        ));
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::XmmFromGpr(XmmFromGpr {
                value: scalar,
                size: width,
            }),
        ));
        src
    };
    let int_size = if prefixes.rex.w {
        OpSize::I64
    } else {
        OpSize::I32
    };
    let converted = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(converted),
        Op::FpToIntScalar(FpToIntScalar {
            value: src,
            fp_size: precision,
            int_size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: map_reg(modrm.reg, &prefixes.rex, true),
            value: converted,
            size: int_size,
        }),
    ));
    Ok(1 + used)
}

fn decode_pshufd(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let shuffle_high_halfwords = match (prefixes.operand_override, prefixes.rep) {
        (true, None) => None,
        (false, Some(0xF2)) => Some(false),
        (false, Some(0xF3)) => Some(true),
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    if prefixes.lock || prefixes.segment.is_some() || prefixes.addr_override || prefixes.rex.w {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let control = *bytes
        .get(cursor + 1 + used)
        .ok_or(crate::DecodeError::Truncated)?;
    let src = if modrm.mod_ == 3 {
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        src
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(3 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(src), Op::LoadVec(LoadVec { addr })));
        src
    };
    let shuffled = alloc_ref(stmts);
    let op = shuffle_high_halfwords.map_or(
        Op::VecShuffle32x4(VecShuffle32x4 { src, control }),
        |is_high| {
            Op::VecShuffleH4(VecShuffleH4 {
                is_high,
                src,
                control,
            })
        },
    );
    stmts.push(Stmt::new(Some(shuffled), op));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
            value: shuffled,
        }),
    ));

    Ok(2 + used)
}

fn decode_packed_binary(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if (!prefixes.operand_override && opcode != 0xc6)
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let control = if opcode == 0xc6 {
        Some(
            *bytes
                .get(cursor + 1 + used)
                .ok_or(crate::DecodeError::Truncated)?,
        )
    } else {
        None
    };
    let len = 1 + used + usize::from(control.is_some());
    let dst_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg { xmm_index: dst_xmm }),
    ));
    let rhs = if modrm.mod_ == 3 {
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        rhs
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(1 + len as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(rhs), Op::LoadVec(LoadVec { addr })));
        rhs
    };
    let result = alloc_ref(stmts);
    let op = if let Some(control) = control {
        Op::VecShuffle2Src(VecShuffle2Src {
            is_pd: prefixes.operand_override,
            lhs,
            rhs,
            control,
        })
    } else {
        let lane = match opcode {
            0xfd | 0xf9 => VecLane::H8,
            0xfe | 0xfa => VecLane::S4,
            0xd4 | 0xfb => VecLane::D2,
            _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
        };
        Op::VecBinOp(VecBinOp {
            op: if matches!(opcode, 0xf9..=0xfb) {
                VecBinOpKind::Sub
            } else {
                VecBinOpKind::Add
            },
            lhs,
            rhs,
            lane,
        })
    };
    stmts.push(Stmt::new(Some(result), op));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));
    Ok(len)
}

fn decode_punpck(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (lane, is_high) = match opcode {
        0x60 => (VecLane::B16, false),
        0x61 => (VecLane::H8, false),
        0x62 => (VecLane::S4, false),
        0x6C => (VecLane::D2, false),
        0x68 => (VecLane::B16, true),
        0x69 => (VecLane::H8, true),
        0x6A => (VecLane::S4, true),
        0x6D => (VecLane::D2, true),
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let dst_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg { xmm_index: dst_xmm }),
    ));
    let rhs = if modrm.mod_ == 3 {
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        rhs
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(rhs), Op::LoadVec(LoadVec { addr })));
        rhs
    };
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecUnpack(VecUnpack {
            is_high,
            lhs,
            rhs,
            lane,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));
    Ok(1 + used)
}

fn decode_vec_cmp(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let kind = if opcode & 0xf0 == 0x70 {
        VecCmpKind::Eq
    } else {
        VecCmpKind::Gt
    };
    let lane = match opcode & 0x0f {
        4 => VecLane::B16,
        5 => VecLane::H8,
        6 => VecLane::S4,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let dst_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg { xmm_index: dst_xmm }),
    ));
    let rhs = if modrm.mod_ == 3 {
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        rhs
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(rhs), Op::LoadVec(LoadVec { addr })));
        rhs
    };
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecCmp(VecCmp {
            kind,
            lhs,
            rhs,
            lane,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));
    Ok(1 + used)
}

fn decode_pmovmskb(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ != 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadVecReg(LoadVecReg {
            xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
        }),
    ));
    let mask = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(mask),
        Op::VecMaskMsb(VecMaskMsb { src_xmm: src }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: map_reg(modrm.reg, &prefixes.rex, true),
            value: mask,
            size: OpSize::I32,
        }),
    ));
    Ok(1 + used)
}

fn decode_double_shift_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if prefixes.lock || prefixes.rep.is_some() || modrm.mod_ != 3 || size == OpSize::I16 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let imm = *bytes.get(cursor + 2).ok_or(crate::DecodeError::Truncated)?;
    let width = u64::from(size.bit_width());
    let count = u64::from(imm) & (width - 1);
    let reg = map_reg(modrm.rm, &prefixes.rex, false);
    let dst = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(dst), Op::LoadReg(LoadReg { reg, size })));
    if count == 0 {
        // An unchanged 32-bit destination still zeroes the high half.
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg,
                value: dst,
                size,
            }),
        ));
        return Ok(3);
    }
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadReg(LoadReg {
            reg: map_reg(modrm.reg, &prefixes.rex, true),
            size,
        }),
    ));
    let (out_shift, in_shift, carry_bit) = if opcode == 0xa4 {
        (BinOpKind::Shl, BinOpKind::Shr, width - count)
    } else {
        (BinOpKind::Shr, BinOpKind::Shl, count - 1)
    };
    let amount = push_constant_ref(stmts, count, size);
    let rest = push_constant_ref(stmts, width - count, size);
    let kept = push_binop_ref(stmts, out_shift, dst, amount, size);
    let incoming = push_binop_ref(stmts, in_shift, src, rest, size);
    let result = push_binop_ref(stmts, BinOpKind::Or, kept, incoming, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg,
            value: result,
            size,
        }),
    ));

    let cf = push_shifted_bit_ref(stmts, dst, carry_bit, size);
    stmts.push(Stmt::new(None, Op::StoreCarry(StoreCarry { value: cf })));
    let of = if count == 1 {
        let changed = push_binop_ref(stmts, BinOpKind::Xor, dst, result, size);
        push_shifted_bit_ref(stmts, changed, width - 1, size)
    } else {
        // OF is undefined for larger counts. Keep the incoming bit.
        push_preserved_flag_ref(stmts, 11)
    };
    let zero = push_constant_ref(stmts, 0, size);
    let zf = push_compare_ref(stmts, CondCode::Eq, result, zero, size);
    let sf = push_shifted_bit_ref(stmts, result, width - 1, size);
    let pf = push_even_parity_low_byte_ref(stmts, result, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreRflagsFromBits(StoreRflagsFromBits {
            pf: Some(pf),
            af: None,
            zf,
            sf,
            of,
        }),
    ));
    Ok(3)
}

fn decode_shift_d_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
        || prefixes.rex.r
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ != 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let kind = match (opcode, modrm.reg) {
        (0x72, 2) | (0x73, 3) => VecShiftKind::LogicalShr,
        (0x72, 6) | (0x73, 7) => VecShiftKind::ShiftL,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let count = *bytes
        .get(cursor + 1 + used)
        .ok_or(crate::DecodeError::Truncated)?;
    let xmm_index = map_xmm_index(modrm.rm, &prefixes.rex, false);
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadVecReg(LoadVecReg { xmm_index }),
    ));
    let shifted = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(shifted),
        if opcode == 0x73 {
            Op::VecShiftBytes(VecShiftBytes {
                src,
                count,
                is_left: kind == VecShiftKind::ShiftL,
            })
        } else {
            Op::VecShiftImm(VecShiftImm {
                kind,
                src,
                count,
                lane: VecLane::S4,
            })
        },
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index,
            value: shifted,
        }),
    ));
    Ok(2 + used)
}

fn decode_vec_logic(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let valid_prefix = match opcode {
        0x54..=0x57 => prefixes.rep.is_none(),
        0xda | 0xdb | 0xde | 0xdf | 0xeb | 0xef | 0xf8 | 0xfc => {
            prefixes.operand_override && prefixes.rep.is_none()
        }
        _ => false,
    };
    if !valid_prefix
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let dst_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);

    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg { xmm_index: dst_xmm }),
    ));
    let rhs = if modrm.mod_ == 3 {
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        rhs
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(rhs), Op::LoadVec(LoadVec { addr })));
        rhs
    };
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecBinOp(VecBinOp {
            op: match opcode {
                0xf8 => VecBinOpKind::Sub,
                0xfc => VecBinOpKind::Add,
                0xda => VecBinOpKind::UMin,
                0xde => VecBinOpKind::UMax,
                0x54 | 0xdb => VecBinOpKind::And,
                0x55 | 0xdf => VecBinOpKind::AndNot,
                0x56 | 0xeb => VecBinOpKind::Or,
                _ => VecBinOpKind::Xor,
            },
            lhs,
            rhs,
            lane: VecLane::B16,
        }),
    ));

    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));

    Ok(1 + used)
}

fn decode_scalar_fp_bin(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !matches!(prefixes.rep, Some(0xF2 | 0xF3))
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
        || prefixes.rex.w
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let precision = if prefixes.rep == Some(0xf3) {
        FpSize::F32
    } else {
        FpSize::F64
    };
    let width = if precision == FpSize::F32 {
        OpSize::I32
    } else {
        OpSize::I64
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm = usize::from(opcode == 0xc2);
    let dst_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg { xmm_index: dst_xmm }),
    ));
    let rhs = if modrm.mod_ == 3 {
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        rhs
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + (used + imm) as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let scalar = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(scalar),
            Op::LoadMem(LoadMem { addr, size: width }),
        ));
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::XmmFromGpr(XmmFromGpr {
                value: scalar,
                size: width,
            }),
        ));
        rhs
    };
    let result = alloc_ref(stmts);
    let operation = if opcode == 0xc2 {
        use VecFpCmpPred::{Eq, Le, Lt, Neq, Nle, Nlt, Ord, Unord};
        let selector = bytes
            .get(cursor + 1 + used)
            .ok_or(crate::DecodeError::Truncated)?;
        let pred = [Eq, Lt, Le, Unord, Neq, Nlt, Nle, Ord][usize::from(selector & 7)];
        Op::VecFpCompare(VecFpCompare {
            lhs,
            rhs,
            size: precision,
            pred,
            is_packed: false,
        })
    } else {
        let op = match opcode {
            0x58 => VecFpBinOpKind::Add,
            0x59 => VecFpBinOpKind::Mul,
            0x5c => VecFpBinOpKind::Sub,
            0x5e => VecFpBinOpKind::Div,
            _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
        };
        Op::VecFpScalarBinOp(VecFpScalarBinOp {
            op,
            lhs,
            rhs,
            size: precision,
        })
    };
    stmts.push(Stmt::new(Some(result), operation));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));
    Ok(1 + used + imm)
}

fn decode_mov_gpr_to_xmm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || !prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = if prefixes.rex.w {
        OpSize::I64
    } else {
        OpSize::I32
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let scalar = if modrm.mod_ == 3 {
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(value),
            Op::LoadReg(LoadReg {
                reg: map_reg(modrm.rm, &prefixes.rex, false),
                size,
            }),
        ));
        value
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadMem(LoadMem { addr, size })));
        value
    };
    let vector = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(vector),
        Op::XmmFromGpr(XmmFromGpr {
            value: scalar,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
            value: vector,
        }),
    ));
    Ok(1 + used)
}

fn decode_mov_xmm_to_gpr(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || !prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = if prefixes.rex.w {
        OpSize::I64
    } else {
        OpSize::I32
    };
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let vector = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(vector),
        Op::LoadVecReg(LoadVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
        }),
    ));
    let scalar = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(scalar),
        Op::GprFromXmm(GprFromXmm {
            value: vector,
            size,
        }),
    ));
    if modrm.mod_ == 3 {
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: map_reg(modrm.rm, &prefixes.rex, false),
                value: scalar,
                size,
            }),
        ));
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: scalar,
                size,
            }),
        ));
    }
    Ok(1 + used)
}

// MOVLPS, MOVLPD and MOVHPD read one qword. MOVHLPS selects a register lane.
fn decode_mov_lane_half(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.lock
        || prefixes.rep.is_some()
        || prefixes.segment.is_some()
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (mr, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let xmm_index = map_xmm_index(mr.reg, &prefixes.rex, true);
    if mr.mod_ == 3 {
        if prefixes.operand_override || opcode != 0x12 {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        // UNPCKHPD with reversed operands keeps the old high destination lane.
        let lhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(lhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(mr.rm, &prefixes.rex, false),
            }),
        ));
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg { xmm_index }),
        ));
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(value),
            Op::VecUnpack(VecUnpack {
                lhs,
                rhs,
                is_high: true,
                lane: VecLane::D2,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreVecReg(StoreVecReg { xmm_index, value }),
        ));
        return Ok(2);
    }
    let used = bytes_for_modrm(&mr, bytes, cursor + 1)?;
    let next = opcode_guest_pc.wrapping_add(2 + used as u64);
    let (addr, len) = emit_addr_with_size_at(mr, prefixes, bytes, cursor + 1, next, stmts)?;
    debug_assert_eq!(len, used);
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadMem(LoadMem {
            addr,
            size: OpSize::I64,
        }),
    ));
    let lhs_xmm = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs_xmm),
        Op::LoadVecReg(LoadVecReg { xmm_index }),
    ));
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecInsertLane(VecInsertLane {
            lhs_xmm,
            value,
            lane_idx: u8::from(opcode == 0x16),
            lane: VecLane::D2,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index,
            value: result,
        }),
    ));
    Ok(1 + used)
}

// MOVQ loads the low half and clears the high half. MOVHPS/MOVLHPS
// retain the old low half and take the source's low half as the new high.
fn decode_xmm_half(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let high = opcode == 0x16;
    if prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
        || prefixes.operand_override
        || (high && prefixes.rep.is_some())
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (mr, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&mr, bytes, cursor + 1)?;
    let dst = map_xmm_index(mr.reg, &prefixes.rex, true);
    let size = OpSize::I64;
    let from_scalar = |stmts: &mut Vec<Stmt>, value| {
        let id = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(id),
            Op::XmmFromGpr(XmmFromGpr { value, size }),
        ));
        id
    };
    let rhs = if mr.mod_ == 3 {
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(mr.rm, &prefixes.rex, false),
            }),
        ));
        if high {
            // MOVLHPS already selects only the low lane. Reuse it directly
            // so the three vector pairs hold source, destination and result.
            src
        } else {
            let lo = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(lo),
                Op::GprFromXmm(GprFromXmm { value: src, size }),
            ));
            from_scalar(stmts, lo)
        }
    } else {
        let next = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, len) = emit_addr_with_size_at(mr, prefixes, bytes, cursor + 1, next, stmts)?;
        debug_assert_eq!(len, used);
        let lo = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(lo), Op::LoadMem(LoadMem { addr, size })));
        from_scalar(stmts, lo)
    };
    let value = if high {
        let lhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(lhs),
            Op::LoadVecReg(LoadVecReg { xmm_index: dst }),
        ));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::VecUnpack(VecUnpack {
                is_high: false,
                lhs,
                rhs,
                lane: VecLane::D2,
            }),
        ));
        result
    } else {
        rhs
    };
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst,
            value,
        }),
    ));
    Ok(1 + used)
}

fn decode_movq_store(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || !prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let vector = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(vector),
        Op::LoadVecReg(LoadVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
        }),
    ));
    let scalar = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(scalar),
        Op::GprFromXmm(GprFromXmm {
            value: vector,
            size: OpSize::I64,
        }),
    ));
    if modrm.mod_ == 3 {
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::XmmFromGpr(XmmFromGpr {
                value: scalar,
                size: OpSize::I64,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreVecReg(StoreVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
                value: result,
            }),
        ));
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: scalar,
                size: OpSize::I64,
            }),
        ));
    }
    Ok(1 + used)
}

fn decode_mov_scalar_memory(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = match (prefixes.rep, prefixes.operand_override) {
        (Some(0xF3), false) => OpSize::I32,
        (Some(0xF2), false) => OpSize::I64,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    if prefixes.lock || prefixes.segment.is_some() || prefixes.addr_override || prefixes.rex.w {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
    let (addr, actual_used) =
        emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
    debug_assert_eq!(actual_used, used);
    let xmm_index = map_xmm_index(modrm.reg, &prefixes.rex, true);
    if opcode == 0x11 {
        let vector = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(vector),
            Op::LoadVecReg(LoadVecReg { xmm_index }),
        ));
        let scalar = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(scalar),
            Op::GprFromXmm(GprFromXmm {
                value: vector,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: scalar,
                size,
            }),
        ));
        return Ok(1 + used);
    }
    let scalar = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(scalar), Op::LoadMem(LoadMem { addr, size })));
    let vector = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(vector),
        Op::XmmFromGpr(XmmFromGpr {
            value: scalar,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index,
            value: vector,
        }),
    ));
    Ok(1 + used)
}

fn decode_ucomi(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = match (prefixes.rep, prefixes.operand_override) {
        (None, false) => FpSize::F32,
        (None, true) => FpSize::F64,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    if prefixes.lock || prefixes.segment.is_some() || prefixes.addr_override || prefixes.rex.w {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
        }),
    ));
    let rhs = if modrm.mod_ == 3 {
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        rhs
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let width = if size == FpSize::F32 {
            OpSize::I32
        } else {
            OpSize::I64
        };
        let scalar = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(scalar),
            Op::LoadMem(LoadMem { addr, size: width }),
        ));
        let rhs = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs),
            Op::XmmFromGpr(XmmFromGpr {
                value: scalar,
                size: width,
            }),
        ));
        rhs
    };
    stmts.push(Stmt::new(
        None,
        Op::WriteFlagsFp(WriteFlagsFp { lhs, rhs, size }),
    ));
    Ok(1 + used)
}

fn decode_descriptor_group(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if (modrm.reg == 2 || modrm.reg == 3)
        && !prefixes.rex.present
        && !prefixes.lock
        && prefixes.segment.is_none()
        && prefixes.rep.is_none()
        && !prefixes.operand_override
        && !prefixes.addr_override
    {
        let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        stmts.push(Stmt::new(
            None,
            Op::Trap(Trap {
                kind: TrapKind::Sigill,
            }),
        ));
        return Ok(1 + modrm_bytes);
    }
    Err(crate::DecodeError::UnsupportedOpcode(opcode))
}

fn decode_two_byte_rm_trap(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    kind: TrapKind,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ != 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    stmts.push(Stmt::new(None, Op::Trap(Trap { kind })));
    Ok(1 + modrm_bytes)
}

fn decode_two_byte_any_rm_trap(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    kind: TrapKind,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    stmts.push(Stmt::new(None, Op::Trap(Trap { kind })));
    Ok(1 + modrm_bytes)
}

fn decode_nop_rm(opcode: u8, bytes: &[u8], cursor: usize) -> Result<usize, crate::DecodeError> {
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.reg != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    Ok(1 + modrm_bytes)
}

fn decode_system_group(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 && modrm.reg == 2 && modrm.rm == 0 {
        return decode_xgetbv(prefixes, opcode, stmts);
    }
    if modrm.mod_ == 3
        && ((modrm.reg == 0 && matches!(modrm.rm, 1..=4))
            || (modrm.reg == 1 && (modrm.rm <= 3 || modrm.rm == 7))
            || (modrm.reg == 2 && matches!(modrm.rm, 1 | 4))
            || modrm.reg == 3
            || (modrm.reg == 7 && modrm.rm == 0))
    {
        if prefixes.rex.present
            || prefixes.lock
            || prefixes.segment.is_some()
            || prefixes.rep.is_some()
            || prefixes.operand_override
            || prefixes.addr_override
        {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        stmts.push(Stmt::new(
            None,
            Op::Trap(Trap {
                kind: TrapKind::Sigill,
            }),
        ));
        return Ok(2);
    }
    if ((modrm.reg == 2 || modrm.reg == 3 || modrm.reg == 7) && modrm.mod_ != 3) || modrm.reg == 6 {
        if prefixes.rex.present
            || prefixes.lock
            || prefixes.segment.is_some()
            || prefixes.rep.is_some()
            || prefixes.operand_override
            || prefixes.addr_override
        {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        stmts.push(Stmt::new(
            None,
            Op::Trap(Trap {
                kind: TrapKind::Sigill,
            }),
        ));
        return Ok(1 + modrm_bytes);
    }
    Err(crate::DecodeError::UnsupportedOpcode(opcode))
}

fn decode_prefetch(opcode: u8, bytes: &[u8], cursor: usize) -> Result<usize, crate::DecodeError> {
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 || modrm.reg > 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    Ok(1 + modrm_bytes)
}

fn decode_prefetchw(opcode: u8, bytes: &[u8], cursor: usize) -> Result<usize, crate::DecodeError> {
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 || modrm.reg > 1 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    Ok(1 + modrm_bytes)
}

fn decode_mmx_state_noop(prefixes: &PrefixSet, opcode: u8) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    Ok(1)
}

fn decode_endbr(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep != Some(0xF3)
        || prefixes.rex.present
        || prefixes.operand_override
        || prefixes.addr_override
        || prefixes.lock
        || prefixes.segment.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    match bytes.get(cursor + 1).copied() {
        Some(0xFA | 0xFB) => Ok(2),
        Some(_) => Err(crate::DecodeError::UnsupportedOpcode(opcode)),
        None => Err(crate::DecodeError::Truncated),
    }
}

fn decode_fence(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ != 3
        && (modrm.reg == 7 || (modrm.reg == 6 && prefixes.operand_override))
        && !prefixes.rex.present
        && !prefixes.lock
        && prefixes.segment.is_none()
        && prefixes.rep.is_none()
        && !prefixes.addr_override
    {
        let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        return Ok(1 + modrm_bytes);
    }
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    if modrm.mod_ != 3 || !(5..=7).contains(&modrm.reg) {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let kind = match modrm.reg {
        5 => FenceKind::Lfence,
        6 => FenceKind::Mfence,
        7 => FenceKind::Sfence,
        _ => unreachable!(),
    };
    stmts.push(Stmt::new(None, Op::Fence(Fence { kind })));
    Ok(2)
}

fn decode_rdtsc(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let counter = stmts.len() as u32;
    stmts.push(Stmt::new(Some(counter), Op::Rdtsc(Rdtsc)));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: counter,
            size: OpSize::I32,
        }),
    ));
    let shift = stmts.len() as u32;
    stmts.push(Stmt::new(
        Some(shift),
        Op::Constant(Constant {
            value: 32,
            size: OpSize::I64,
        }),
    ));
    let high = stmts.len() as u32;
    stmts.push(Stmt::new(
        Some(high),
        Op::BinOp(BinOp {
            op: BinOpKind::Shr,
            lhs: counter,
            rhs: shift,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: high,
            size: OpSize::I32,
        }),
    ));
    Ok(1)
}

fn decode_xgetbv(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let value = stmts.len() as u32;
    stmts.push(Stmt::new(Some(value), Op::Xgetbv(Xgetbv)));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value,
            size: OpSize::I32,
        }),
    ));
    let shift = stmts.len() as u32;
    stmts.push(Stmt::new(
        Some(shift),
        Op::Constant(Constant {
            value: 32,
            size: OpSize::I64,
        }),
    ));
    let high = stmts.len() as u32;
    stmts.push(Stmt::new(
        Some(high),
        Op::BinOp(BinOp {
            op: BinOpKind::Shr,
            lhs: value,
            rhs: shift,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: high,
            size: OpSize::I32,
        }),
    ));
    Ok(2)
}

fn decode_syscall(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    stmts.push(Stmt::new(None, Op::Syscall(Syscall)));
    Ok(1)
}

fn decode_ud2(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    stmts.push(Stmt::new(
        None,
        Op::Trap(Trap {
            kind: TrapKind::Sigill,
        }),
    ));
    Ok(1)
}

fn decode_one_byte_trap(
    prefixes: &PrefixSet,
    opcode: u8,
    kind: TrapKind,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    stmts.push(Stmt::new(None, Op::Trap(Trap { kind })));
    Ok(1)
}

fn decode_two_byte_trap(
    prefixes: &PrefixSet,
    opcode: u8,
    kind: TrapKind,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    stmts.push(Stmt::new(None, Op::Trap(Trap { kind })));
    Ok(1)
}

fn decode_cache_trap(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let valid_plain = prefixes.rep.is_none();
    let valid_wbnoinvd = opcode == 0x09 && prefixes.rep == Some(0xF3);
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
        || (!valid_plain && !valid_wbnoinvd)
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    stmts.push(Stmt::new(
        None,
        Op::Trap(Trap {
            kind: TrapKind::Sigill,
        }),
    ));
    Ok(1)
}

fn decode_int_imm8(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
    stmts.push(Stmt::new(
        None,
        Op::Trap(Trap {
            kind: TrapKind::Sigtrap,
        }),
    ));
    Ok(2)
}

fn decode_legacy_invalid_imm8(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
    stmts.push(Stmt::new(
        None,
        Op::Trap(Trap {
            kind: TrapKind::Sigill,
        }),
    ));
    Ok(2)
}

fn decode_io_trap_imm8(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
    stmts.push(Stmt::new(
        None,
        Op::Trap(Trap {
            kind: TrapKind::Sigill,
        }),
    ));
    Ok(2)
}

fn decode_cpuid(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    stmts.push(Stmt::new(None, Op::Cpuid(Cpuid)));
    Ok(1)
}

fn decode_cond_jump_rel8(
    _prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let opcode = *bytes.get(cursor).ok_or(crate::DecodeError::Truncated)?;
    let condition = opcode & 0x0f;
    let cc = if matches!(condition, 0x02 | 0x03) {
        push_carry_jcc_flags(stmts, condition == 0x02)
    } else if let Some(cc) = jcc_condition(opcode) {
        cc
    } else if matches!(condition, 0x0a | 0x0b) {
        push_parity_jcc_flags(stmts, condition == 0x0a)
    } else {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    };
    let rel = i64::from(i8::from_le_bytes([*bytes
        .get(cursor + 1)
        .ok_or(crate::DecodeError::Truncated)?]));
    let fallthrough = add_signed_disp(opcode_guest_pc, 2);
    let target = add_signed_disp(fallthrough, rel);
    stmts.push(Stmt::new(
        None,
        Op::CondJumpRel(CondJumpRel {
            cc,
            target_guest_pc: target,
            fallthrough_guest_pc: fallthrough,
        }),
    ));
    Ok(2)
}

fn decode_cond_jump_rel32(
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let condition = opcode & 0x0f;
    let cc = if matches!(condition, 0x02 | 0x03) {
        push_carry_jcc_flags(stmts, condition == 0x02)
    } else if let Some(cc) = jcc_condition(opcode) {
        cc
    } else if matches!(condition, 0x0a | 0x0b) {
        push_parity_jcc_flags(stmts, condition == 0x0a)
    } else {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    };
    let rel_bytes = bytes
        .get(cursor + 2..cursor + 6)
        .ok_or(crate::DecodeError::Truncated)?;
    let rel = i64::from(i32::from_le_bytes(
        rel_bytes
            .try_into()
            .map_err(|_| crate::DecodeError::Truncated)?,
    ));
    let fallthrough = add_signed_disp(opcode_guest_pc, 6);
    let target = add_signed_disp(fallthrough, rel);
    stmts.push(Stmt::new(
        None,
        Op::CondJumpRel(CondJumpRel {
            cc,
            target_guest_pc: target,
            fallthrough_guest_pc: fallthrough,
        }),
    ));
    Ok(5)
}

fn push_parity_jcc_flags(stmts: &mut Vec<Stmt>, jump_if_parity: bool) -> CondCode {
    push_rflags_bit_condition(stmts, 1 << 2, jump_if_parity)
}

fn push_carry_jcc_flags(stmts: &mut Vec<Stmt>, jump_if_carry: bool) -> CondCode {
    push_rflags_bit_condition(stmts, 1, jump_if_carry)
}

fn push_rflags_bit_condition(stmts: &mut Vec<Stmt>, mask: u64, jump_if_set: bool) -> CondCode {
    let rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(rflags), Op::LoadRflags(LoadRflags)));
    let flag_mask = push_constant_ref(stmts, mask, OpSize::I64);
    let flag = push_binop_ref(stmts, BinOpKind::And, rflags, flag_mask, OpSize::I64);
    let zero = push_constant_ref(stmts, 0, OpSize::I64);
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags {
            lhs: flag,
            rhs: zero,
            size: OpSize::I64,
        }),
    ));
    if jump_if_set {
        CondCode::Ne
    } else {
        CondCode::Eq
    }
}

fn decode_call_rel32(
    _prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let imm = read_imm(bytes, cursor + 1, 4)?;
    let rel = i64::from(i32::from_le_bytes(
        imm.to_le_bytes()[0..4]
            .try_into()
            .map_err(|_| crate::DecodeError::Truncated)?,
    ));
    let fallthrough = add_signed_disp(opcode_guest_pc, 5);
    let target = add_signed_disp(fallthrough, rel);
    stmts.push(Stmt::new(
        None,
        Op::CallRel(CallRel {
            target_guest_pc: target,
            return_guest_pc: fallthrough,
        }),
    ));
    Ok(5)
}

fn decode_jump_rel8(
    _prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let rel = i64::from(i8::from_le_bytes([*bytes
        .get(cursor + 1)
        .ok_or(crate::DecodeError::Truncated)?]));
    let target = add_signed_disp(add_signed_disp(opcode_guest_pc, 2), rel);
    stmts.push(Stmt::new(
        None,
        Op::JumpRel(JumpRel {
            target_guest_pc: target,
        }),
    ));
    Ok(2)
}

fn decode_jump_rel32(
    _prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let imm = i64::from(i32::from_le_bytes(
        read_imm(bytes, cursor + 1, 4)?.to_le_bytes()[0..4]
            .try_into()
            .map_err(|_| crate::DecodeError::Truncated)?,
    ));
    let target = add_signed_disp(add_signed_disp(opcode_guest_pc, 5), imm);
    stmts.push(Stmt::new(
        None,
        Op::JumpRel(JumpRel {
            target_guest_pc: target,
        }),
    ));
    Ok(5)
}

fn decode_jrcxz_rel8(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xE3));
    }

    let rel = i64::from(i8::from_le_bytes([*bytes
        .get(cursor + 1)
        .ok_or(crate::DecodeError::Truncated)?]));
    let fallthrough = add_signed_disp(opcode_guest_pc, 2);
    let target = add_signed_disp(fallthrough, rel);
    let size = if prefixes.addr_override {
        OpSize::I32
    } else {
        OpSize::I64
    };
    let rcx = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rcx),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rcx,
            size,
        }),
    ));
    let zero = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zero),
        Op::Constant(Constant { value: 0, size }),
    ));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags {
            lhs: rcx,
            rhs: zero,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::CondJumpRel(CondJumpRel {
            cc: CondCode::Eq,
            target_guest_pc: target,
            fallthrough_guest_pc: fallthrough,
        }),
    ));
    Ok(2)
}

fn decode_loop_rel8(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xE2));
    }

    let rel = i64::from(i8::from_le_bytes([*bytes
        .get(cursor + 1)
        .ok_or(crate::DecodeError::Truncated)?]));
    let fallthrough = add_signed_disp(opcode_guest_pc, 2);
    let target = add_signed_disp(fallthrough, rel);
    let size = if prefixes.addr_override {
        OpSize::I32
    } else {
        OpSize::I64
    };

    let counter = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(counter),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rcx,
            size,
        }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant { value: 1, size }),
    ));
    let decremented = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(decremented),
        Op::BinOp(BinOp {
            op: BinOpKind::Sub,
            lhs: counter,
            rhs: one,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rcx,
            value: decremented,
            size,
        }),
    ));
    let zero = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zero),
        Op::Constant(Constant { value: 0, size }),
    ));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags {
            lhs: decremented,
            rhs: zero,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::CondJumpRel(CondJumpRel {
            cc: CondCode::Ne,
            target_guest_pc: target,
            fallthrough_guest_pc: fallthrough,
        }),
    ));
    Ok(2)
}

fn decode_ret(
    prefixes: &PrefixSet,
    _bytes: &[u8],
    _cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xC3));
    }
    stmts.push(Stmt::new(None, Op::Return(Return)));
    Ok(1)
}

fn decode_ret_imm16(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xC2));
    }
    let imm = read_imm(bytes, cursor + 1, 2)?;
    let pop_bytes = imm + 8;
    stmts.push(Stmt::new(None, Op::RetAdjusted(RetAdjusted { pop_bytes })));
    Ok(3)
}

fn decode_leave(prefixes: &PrefixSet, stmts: &mut Vec<Stmt>) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.operand_override
        || prefixes.lock
        || prefixes.segment.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xC9));
    }

    let rbp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rbp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rbp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rsp,
            value: rbp,
            size: OpSize::I64,
        }),
    ));
    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadMem(LoadMem {
            addr: rsp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rbp,
            value,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: 8 })));
    Ok(1)
}

fn decode_enter(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.operand_override
        || prefixes.addr_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xC8));
    }

    let alloc_size = read_imm(bytes, cursor + 1, 2)?;
    let nesting = *bytes.get(cursor + 3).ok_or(crate::DecodeError::Truncated)?;
    if nesting != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(0xC8));
    }

    let rbp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rbp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rbp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::RspAdjust(RspAdjust { delta_bytes: -8 }),
    ));
    let rsp_after_push = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp_after_push),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreMem(StoreMem {
            addr: rsp_after_push,
            value: rbp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rbp,
            value: rsp_after_push,
            size: OpSize::I64,
        }),
    ));
    if alloc_size != 0 {
        stmts.push(Stmt::new(
            None,
            Op::RspAdjust(RspAdjust {
                delta_bytes: -(alloc_size as i64),
            }),
        ));
    }
    Ok(4)
}

fn emit_alu_flags_preserve_carry(
    stmts: &mut Vec<Stmt>,
    op: BinOpKind,
    lhs: Ref,
    rhs: Ref,
    size: OpSize,
) {
    let result = push_binop_ref(stmts, op, lhs, rhs, size);
    // Publish NZCV while lhs/rhs still occupy their original physical slots.
    // The PF/AF graph below uses non-flag-setting operations, so NZCV remains
    // valid until StoreRflagsFromNzcv serializes it to the guest frame. This
    // ordering matters once a fused block wraps the eight-register value pool.
    stmts.push(Stmt::new(
        None,
        Op::AluFlagsPreserveCarry(AluFlagsPreserveCarry { op, lhs, rhs, size }),
    ));
    let (pf, af) = push_pf_af_for_alu(stmts, op, lhs, rhs, result, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv {
            carry: RflagsCarryMode::Preserve,
            pf,
            af,
        }),
    ));
}

fn decode_group4(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(0xFE));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let kind = match modrm.reg {
        0 => BinOpKind::Add,
        1 => BinOpKind::Sub,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(0xFE)),
    };
    let size = OpSize::I8;
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant { value: 1, size }),
    ));

    if modrm.mod_ == 3 {
        let reg = map_reg(modrm.rm, &prefixes.rex, false);
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadReg(LoadReg { reg, size })));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: kind,
                lhs: value,
                rhs: one,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg,
                value: result,
                size,
            }),
        ));
        emit_alu_flags_preserve_carry(stmts, kind, value, one, size);
        Ok(2)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let addr = if prefixes.addr_override {
            let mask = emit_addr_const(stmts, u64::from(u32::MAX));
            emit_addr_binop(stmts, BinOpKind::And, addr, mask)
        } else {
            addr
        };
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadMem(LoadMem { addr, size })));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: kind,
                lhs: value,
                rhs: one,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: result,
                size,
            }),
        ));
        emit_alu_flags_preserve_carry(stmts, kind, value, one, size);
        Ok(1 + used)
    }
}

fn decode_group5(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;

    match modrm.reg {
        // inc r/m
        0 => {
            let one = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(one),
                Op::Constant(Constant { value: 1, size }),
            ));
            if modrm.mod_ == 3 {
                let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadReg(LoadReg { reg: dst_reg, size }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: value_ref,
                        rhs: one,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: dst_reg,
                        value: result_ref,
                        size,
                    }),
                ));
                emit_alu_flags_preserve_carry(stmts, BinOpKind::Add, value_ref, one, size);
                Ok(2)
            } else {
                let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
                let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
                let (addr_ref, actual_used) =
                    emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
                debug_assert_eq!(actual_used, used);
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: value_ref,
                        rhs: one,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: addr_ref,
                        value: result_ref,
                        size,
                    }),
                ));
                emit_alu_flags_preserve_carry(stmts, BinOpKind::Add, value_ref, one, size);
                Ok(1 + used)
            }
        }
        // dec r/m
        1 => {
            let one = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(one),
                Op::Constant(Constant { value: 1, size }),
            ));
            if modrm.mod_ == 3 {
                let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadReg(LoadReg { reg: dst_reg, size }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: value_ref,
                        rhs: one,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: dst_reg,
                        value: result_ref,
                        size,
                    }),
                ));
                emit_alu_flags_preserve_carry(stmts, BinOpKind::Sub, value_ref, one, size);
                Ok(2)
            } else {
                let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
                let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
                let (addr_ref, actual_used) =
                    emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
                debug_assert_eq!(actual_used, used);
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: value_ref,
                        rhs: one,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: addr_ref,
                        value: result_ref,
                        size,
                    }),
                ));
                emit_alu_flags_preserve_carry(stmts, BinOpKind::Sub, value_ref, one, size);
                Ok(1 + used)
            }
        }
        // call r/m
        2 => {
            // Near indirect call: the target operand is forced to 64-bit in
            // 64-bit mode (REX.W / 0x66 do not change it), so the full guest PC
            // is loaded — a 32-bit load would truncate a >4 GiB target.
            let size = OpSize::I64;
            if modrm.mod_ == 3 {
                let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let target_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(target_ref),
                    Op::LoadReg(LoadReg { reg: src_reg, size }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::CallReg(CallReg {
                        target: target_ref,
                        return_guest_pc: add_signed_disp(opcode_guest_pc, 2),
                    }),
                ));
                Ok(2)
            } else {
                let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
                let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
                let (addr_ref, actual_used) =
                    emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
                debug_assert_eq!(actual_used, used);
                let target_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(target_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::CallReg(CallReg {
                        target: target_ref,
                        return_guest_pc: add_signed_disp(opcode_guest_pc, (1 + used) as i64),
                    }),
                ));
                Ok(1 + used)
            }
        }
        // jmp r/m
        4 => {
            // Near indirect jump: target operand is forced to 64-bit (see call).
            let size = OpSize::I64;
            if modrm.mod_ == 3 {
                let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let target_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(target_ref),
                    Op::LoadReg(LoadReg { reg: src_reg, size }),
                ));
                stmts.push(Stmt::new(None, Op::JumpReg(JumpReg { target: target_ref })));
                Ok(2)
            } else {
                let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
                let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
                let (addr_ref, actual_used) =
                    emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
                debug_assert_eq!(actual_used, used);
                let target_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(target_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(None, Op::JumpReg(JumpReg { target: target_ref })));
                Ok(1 + used)
            }
        }
        // push r/m64
        6 => {
            let value = if modrm.mod_ == 3 {
                let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let value = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value),
                    Op::LoadReg(LoadReg {
                        reg: src_reg,
                        size: OpSize::I64,
                    }),
                ));
                value
            } else {
                let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
                let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
                let (addr_ref, actual_used) =
                    emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
                debug_assert_eq!(actual_used, used);
                let value = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size: OpSize::I64,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::RspAdjust(RspAdjust { delta_bytes: -8 }),
                ));
                let rsp = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(rsp),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: rsp,
                        value,
                        size: OpSize::I64,
                    }),
                ));
                return Ok(1 + used);
            };

            stmts.push(Stmt::new(
                None,
                Op::RspAdjust(RspAdjust { delta_bytes: -8 }),
            ));
            let rsp = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(rsp),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rsp,
                    size: OpSize::I64,
                }),
            ));
            stmts.push(Stmt::new(
                None,
                Op::StoreMem(StoreMem {
                    addr: rsp,
                    value,
                    size: OpSize::I64,
                }),
            ));
            Ok(2)
        }
        _ => Err(crate::DecodeError::UnsupportedOpcode(0xFF)),
    }
}

// DIV/IDIV (/6,/7). Narrow forms use the architectural full dividend:
// AX / r/m8, DX:AX / r/m16, and EDX:EAX / r/m32. The 64-bit form now emits
// explicit wide-division IR for RDX:RAX / r/m64. #DE delivery for divide by
// zero and quotient overflow is still a runtime/backend boundary item.
fn emit_rax_rdx_pair(
    stmts: &mut Vec<Stmt>,
    rax_ref: Ref,
    rhs_ref: Ref,
    size: OpSize,
    lo_kind: BinOpKind,
    hi_kind: BinOpKind,
) {
    let lo_ref = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lo_ref),
        Op::BinOp(BinOp {
            op: lo_kind,
            lhs: rax_ref,
            rhs: rhs_ref,
            size,
        }),
    ));
    let hi_ref = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(hi_ref),
        Op::BinOp(BinOp {
            op: hi_kind,
            lhs: rax_ref,
            rhs: rhs_ref,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: lo_ref,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: hi_ref,
            size,
        }),
    ));
}

fn emit_div_idiv_pair(
    stmts: &mut Vec<Stmt>,
    rax_ref: Ref,
    rhs_ref: Ref,
    size: OpSize,
    is_signed: bool,
) {
    if size == OpSize::I64 {
        let rdx_ref = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rdx_ref),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rdx,
                size,
            }),
        ));
        emit_divisor_zero_trap(stmts, rhs_ref);
        let quotient = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(quotient),
            Op::WideDiv(WideDiv {
                high: rdx_ref,
                low: rax_ref,
                divisor: rhs_ref,
                signed: is_signed,
                result: WideDivResult::Quotient,
            }),
        ));
        let remainder = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(remainder),
            Op::WideDiv(WideDiv {
                high: rdx_ref,
                low: rax_ref,
                divisor: rhs_ref,
                signed: is_signed,
                result: WideDivResult::Remainder,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                value: quotient,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rdx,
                value: remainder,
                size,
            }),
        ));
        return;
    }

    let dividend = if size == OpSize::I8 {
        let ax = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(ax),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rax,
                size: OpSize::I16,
            }),
        ));
        emit_extend_to_i64(stmts, ax, OpSize::I16, is_signed)
    } else {
        let low = emit_extend_to_i64(stmts, rax_ref, size, false);
        let rdx = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rdx),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rdx,
                size,
            }),
        ));
        let high = emit_extend_to_i64(stmts, rdx, size, false);
        let shift = push_constant_ref(stmts, u64::from(size.bit_width()), OpSize::I64);
        let shifted_high = push_binop_ref(stmts, BinOpKind::Shl, high, shift, OpSize::I64);
        let combined = push_binop_ref(stmts, BinOpKind::Or, shifted_high, low, OpSize::I64);
        if is_signed && size == OpSize::I16 {
            emit_extend_to_i64(stmts, combined, OpSize::I32, true)
        } else {
            combined
        }
    };

    // Materialize the divisor only after the dividend is complete. The Rust
    // migration backend currently maps SSA refs through an eight-register ring;
    // extending the divisor earlier let a later shifted-high dividend ref reuse
    // and overwrite its physical register before UDIV/SDIV consumed it.
    // All work above is temporary-only, so divisor-zero and quotient-overflow
    // traps still occur before RAX/RDX are architecturally modified.
    let divisor = emit_extend_to_i64(stmts, rhs_ref, size, is_signed);
    emit_divisor_zero_trap(stmts, divisor);

    let quotient = push_binop_ref(
        stmts,
        if is_signed {
            BinOpKind::SDiv
        } else {
            BinOpKind::UDiv
        },
        dividend,
        divisor,
        OpSize::I64,
    );
    let remainder = push_binop_ref(
        stmts,
        if is_signed {
            BinOpKind::SMod
        } else {
            BinOpKind::UMod
        },
        dividend,
        divisor,
        OpSize::I64,
    );
    emit_div_quotient_overflow_trap(stmts, quotient, size, is_signed);

    if size == OpSize::I8 {
        let quotient_byte = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(quotient_byte),
            Op::Truncate(Truncate {
                value: quotient,
                to_size: OpSize::I8,
            }),
        ));
        let remainder_byte = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(remainder_byte),
            Op::Truncate(Truncate {
                value: remainder,
                to_size: OpSize::I8,
            }),
        ));
        let quotient_word = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(quotient_word),
            Op::Extend(Extend {
                value: quotient_byte,
                from_size: OpSize::I8,
                to_size: OpSize::I16,
                is_signed: false,
            }),
        ));
        let remainder_word = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(remainder_word),
            Op::Extend(Extend {
                value: remainder_byte,
                from_size: OpSize::I8,
                to_size: OpSize::I16,
                is_signed: false,
            }),
        ));
        let shift = push_constant_ref(stmts, 8, OpSize::I16);
        let rem_hi = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rem_hi),
            Op::BinOp(BinOp {
                op: BinOpKind::Shl,
                lhs: remainder_word,
                rhs: shift,
                size: OpSize::I16,
            }),
        ));
        let ax = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(ax),
            Op::BinOp(BinOp {
                op: BinOpKind::Or,
                lhs: rem_hi,
                rhs: quotient_word,
                size: OpSize::I16,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                value: ax,
                size: OpSize::I16,
            }),
        ));
        return;
    }

    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: quotient,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: remainder,
            size,
        }),
    ));
}

fn emit_extend_to_i64(
    stmts: &mut Vec<Stmt>,
    value: Ref,
    from_size: OpSize,
    is_signed: bool,
) -> Ref {
    if from_size == OpSize::I64 {
        return value;
    }
    let extended = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(extended),
        Op::Extend(Extend {
            value,
            from_size,
            to_size: OpSize::I64,
            is_signed,
        }),
    ));
    extended
}

fn emit_mul_imul_pair(
    stmts: &mut Vec<Stmt>,
    rax_ref: Ref,
    rhs_ref: Ref,
    size: OpSize,
    is_signed: bool,
) {
    if size == OpSize::I64 {
        emit_rax_rdx_pair(
            stmts,
            rax_ref,
            rhs_ref,
            size,
            BinOpKind::Mul,
            if is_signed {
                BinOpKind::SMulHi
            } else {
                BinOpKind::UMulHi
            },
        );
        return;
    }

    let lhs = emit_extend_to_i64(stmts, rax_ref, size, is_signed);
    let rhs = emit_extend_to_i64(stmts, rhs_ref, size, is_signed);
    let product = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(product),
        Op::BinOp(BinOp {
            op: BinOpKind::Mul,
            lhs,
            rhs,
            size: OpSize::I64,
        }),
    ));

    if size == OpSize::I8 {
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                value: product,
                size: OpSize::I16,
            }),
        ));
        return;
    }

    let shift = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(shift),
        Op::Constant(Constant {
            value: u64::from(size.bit_width()),
            size: OpSize::I64,
        }),
    ));
    let high = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(high),
        Op::BinOp(BinOp {
            op: BinOpKind::Shr,
            lhs: product,
            rhs: shift,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: product,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: high,
            size,
        }),
    ));
}

// PUSHFQ partial model (9C). Push the persistent RFLAGS subset with the
// architectural reserved bit 1 forced: rsp_new = rsp - 8; [rsp_new] =
// rflags | 0x2; rsp = rsp_new.
fn decode_pushfq(stmts: &mut Vec<Stmt>) -> usize {
    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    let eight = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(eight),
        Op::Constant(Constant {
            value: 8,
            size: OpSize::I64,
        }),
    ));
    let new_rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_rsp),
        Op::BinOp(BinOp {
            op: BinOpKind::Sub,
            lhs: rsp,
            rhs: eight,
            size: OpSize::I64,
        }),
    ));
    let rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(rflags), Op::LoadRflags(LoadRflags)));
    let reserved = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(reserved),
        Op::Constant(Constant {
            value: 2,
            size: OpSize::I64,
        }),
    ));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::BinOp(BinOp {
            op: BinOpKind::Or,
            lhs: rflags,
            rhs: reserved,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreMemTSO(StoreMemTSO {
            addr: new_rsp,
            value: flags,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rsp,
            value: new_rsp,
            size: OpSize::I64,
        }),
    ));
    1
}

// POPFQ partial model (9D). Restore the persistent RFLAGS subset from the
// popped value; the backend synchronizes the dedicated CF slot from bit 0.
// rsp is still advanced by 8.
fn decode_popfq(stmts: &mut Vec<Stmt>) -> usize {
    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::LoadMemTSO(LoadMemTSO {
            addr: rsp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreRflags(StoreRflags { value: flags }),
    ));
    let eight = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(eight),
        Op::Constant(Constant {
            value: 8,
            size: OpSize::I64,
        }),
    ));
    let new_rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_rsp),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rsp,
            rhs: eight,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rsp,
            value: new_rsp,
            size: OpSize::I64,
        }),
    ));
    1
}

fn decode_lahf(stmts: &mut Vec<Stmt>) -> usize {
    let rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(rflags), Op::LoadRflags(LoadRflags)));
    let lahf_mask = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lahf_mask),
        Op::Constant(Constant {
            value: 0xD7,
            size: OpSize::I64,
        }),
    ));
    let flags_byte = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags_byte),
        Op::BinOp(BinOp {
            op: BinOpKind::And,
            lhs: rflags,
            rhs: lahf_mask,
            size: OpSize::I64,
        }),
    ));
    let ah_shift = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(ah_shift),
        Op::Constant(Constant {
            value: 8,
            size: OpSize::I64,
        }),
    ));
    let shifted_flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(shifted_flags),
        Op::BinOp(BinOp {
            op: BinOpKind::Shl,
            lhs: flags_byte,
            rhs: ah_shift,
            size: OpSize::I64,
        }),
    ));
    let rax = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rax),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size: OpSize::I64,
        }),
    ));
    let clear_ah = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(clear_ah),
        Op::Constant(Constant {
            value: !0xFF00_u64,
            size: OpSize::I64,
        }),
    ));
    let rax_without_ah = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rax_without_ah),
        Op::BinOp(BinOp {
            op: BinOpKind::And,
            lhs: rax,
            rhs: clear_ah,
            size: OpSize::I64,
        }),
    ));
    let new_rax = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_rax),
        Op::BinOp(BinOp {
            op: BinOpKind::Or,
            lhs: rax_without_ah,
            rhs: shifted_flags,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: new_rax,
            size: OpSize::I64,
        }),
    ));
    1
}

fn decode_sahf(stmts: &mut Vec<Stmt>) -> usize {
    let rax = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rax),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size: OpSize::I64,
        }),
    ));
    let ah_shift = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(ah_shift),
        Op::Constant(Constant {
            value: 8,
            size: OpSize::I64,
        }),
    ));
    let ah = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(ah),
        Op::BinOp(BinOp {
            op: BinOpKind::Shr,
            lhs: rax,
            rhs: ah_shift,
            size: OpSize::I64,
        }),
    ));
    let sahf_mask = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(sahf_mask),
        Op::Constant(Constant {
            value: 0xD5,
            size: OpSize::I64,
        }),
    ));
    let flags_from_ah = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags_from_ah),
        Op::BinOp(BinOp {
            op: BinOpKind::And,
            lhs: ah,
            rhs: sahf_mask,
            size: OpSize::I64,
        }),
    ));
    let rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(rflags), Op::LoadRflags(LoadRflags)));
    let clear_sahf_bits = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(clear_sahf_bits),
        Op::Constant(Constant {
            value: !0xD5_u64,
            size: OpSize::I64,
        }),
    ));
    let preserved_rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(preserved_rflags),
        Op::BinOp(BinOp {
            op: BinOpKind::And,
            lhs: rflags,
            rhs: clear_sahf_bits,
            size: OpSize::I64,
        }),
    ));
    let new_rflags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_rflags),
        Op::BinOp(BinOp {
            op: BinOpKind::Or,
            lhs: preserved_rflags,
            rhs: flags_from_ah,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreRflags(StoreRflags { value: new_rflags }),
    ));
    1
}

fn decode_group3(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = if opcode == 0xF6 {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let all_ones = size.mask();
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let after_operand = opcode_guest_pc.wrapping_add(1 + modrm_bytes as u64);

    match modrm.reg {
        // test r/m, imm: flags = dst & imm
        0 => {
            let imm_offset = cursor + 1 + modrm_bytes;
            let imm_bytes = if opcode == 0xF6 {
                1
            } else if size == OpSize::I16 {
                2
            } else {
                4
            };
            let mut imm = read_imm(bytes, imm_offset, imm_bytes)?;
            if opcode == 0xF7 && size == OpSize::I64 {
                imm = i64::from(imm as i32).cast_unsigned();
            }
            let rhs = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(rhs),
                Op::Constant(Constant { value: imm, size }),
            ));
            let lhs = if modrm.mod_ == 3 {
                let lhs_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let r = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(r),
                    Op::LoadReg(LoadReg { reg: lhs_reg, size }),
                ));
                r
            } else {
                let (addr_ref, used) = emit_addr_with_size_at(
                    modrm,
                    prefixes,
                    bytes,
                    cursor + 1,
                    after_operand.wrapping_add(imm_bytes as u64),
                    stmts,
                )?;
                debug_assert_eq!(used, modrm_bytes);
                let r = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(r),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                r
            };
            push_alu_flags(stmts, BinOpKind::And, lhs, rhs, size);
            Ok(1 + modrm_bytes + imm_bytes)
        }
        // not (ones complement): dst = all_ones XOR dst
        2 => {
            if modrm.mod_ == 3 {
                let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadReg(LoadReg { reg: dst_reg, size }),
                ));
                let mask_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(mask_ref),
                    Op::Constant(Constant {
                        value: all_ones,
                        size,
                    }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Xor,
                        lhs: value_ref,
                        rhs: mask_ref,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: dst_reg,
                        value: result_ref,
                        size,
                    }),
                ));
                Ok(2)
            } else {
                let (addr_ref, used) = emit_addr_with_size_at(
                    modrm,
                    prefixes,
                    bytes,
                    cursor + 1,
                    after_operand,
                    stmts,
                )?;
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                let mask_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(mask_ref),
                    Op::Constant(Constant {
                        value: all_ones,
                        size,
                    }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Xor,
                        lhs: value_ref,
                        rhs: mask_ref,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: addr_ref,
                        value: result_ref,
                        size,
                    }),
                ));
                Ok(1 + used)
            }
        }
        // neg: dst = 0 - dst
        3 => {
            if modrm.mod_ == 3 {
                let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadReg(LoadReg { reg: dst_reg, size }),
                ));
                let zero_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(zero_ref),
                    Op::Constant(Constant { value: 0, size }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: zero_ref,
                        rhs: value_ref,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: dst_reg,
                        value: result_ref,
                        size,
                    }),
                ));
                push_alu_flags(stmts, BinOpKind::Sub, zero_ref, value_ref, size);
                Ok(2)
            } else {
                let (addr_ref, used) = emit_addr_with_size_at(
                    modrm,
                    prefixes,
                    bytes,
                    cursor + 1,
                    after_operand,
                    stmts,
                )?;
                let value_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(value_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                let zero_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(zero_ref),
                    Op::Constant(Constant { value: 0, size }),
                ));
                let result_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(result_ref),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: zero_ref,
                        rhs: value_ref,
                        size,
                    }),
                ));
                stmts.push(Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: addr_ref,
                        value: result_ref,
                        size,
                    }),
                ));
                push_alu_flags(stmts, BinOpKind::Sub, zero_ref, value_ref, size);
                Ok(1 + used)
            }
        }
        // mul/imul (/4,/5) + div/idiv (/6,/7).
        4..=7 => {
            let rax_ref = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(rax_ref),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rax,
                    size,
                }),
            ));
            let (rhs_ref, used) = if modrm.mod_ == 3 {
                let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
                let rhs_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(rhs_ref),
                    Op::LoadReg(LoadReg { reg: src_reg, size }),
                ));
                (rhs_ref, 1)
            } else {
                let (addr_ref, used) = emit_addr_with_size_at(
                    modrm,
                    prefixes,
                    bytes,
                    cursor + 1,
                    after_operand,
                    stmts,
                )?;
                let rhs_ref = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(rhs_ref),
                    Op::LoadMem(LoadMem {
                        addr: addr_ref,
                        size,
                    }),
                ));
                (rhs_ref, used)
            };
            match modrm.reg {
                4 => emit_mul_imul_pair(stmts, rax_ref, rhs_ref, size, false),
                5 => emit_mul_imul_pair(stmts, rax_ref, rhs_ref, size, true),
                6 => emit_div_idiv_pair(stmts, rax_ref, rhs_ref, size, false),
                _ => emit_div_idiv_pair(stmts, rax_ref, rhs_ref, size, true),
            }
            Ok(1 + used)
        }
        _ => Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    }
}

fn jcc_condition(opcode: u8) -> Option<CondCode> {
    match opcode & 0x0F {
        0x0 => Some(CondCode::Ov),
        0x1 => Some(CondCode::NoOv),
        0x2 => Some(CondCode::Nc),
        0x3 => Some(CondCode::Cc),
        0x4 => Some(CondCode::Eq),
        0x5 => Some(CondCode::Ne),
        0x6 => Some(CondCode::Ule),
        0x7 => Some(CondCode::Ugt),
        0x8 => Some(CondCode::Mi),
        0x9 => Some(CondCode::Pl),
        0xC => Some(CondCode::Slt),
        0xD => Some(CondCode::Sge),
        0xE => Some(CondCode::Sle),
        0xF => Some(CondCode::Sgt),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Instruction decoders
// ---------------------------------------------------------------------------

fn decode_mov_rm_r(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    decode_mov_rm_r_with_size(prefixes, bytes, cursor, opcode_guest_pc, stmts, size)
}

fn decode_mov_rm_r_with_size(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    size: OpSize,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let source_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let value_ref = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value_ref),
        Op::LoadReg(LoadReg {
            reg: source_reg,
            size,
        }),
    ));

    if modrm.mod_ == 3 {
        let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: dst_reg,
                value: value_ref,
                size,
            }),
        ));
        Ok(2)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr: addr_ref,
                value: value_ref,
                size,
            }),
        ));
        Ok(1 + used)
    }
}

fn decode_mov_moffs(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.lock || prefixes.rep.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = match opcode {
        0xA0 | 0xA2 => OpSize::I8,
        0xA1 | 0xA3 => operand_size(prefixes, true),
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let addr_bytes = if prefixes.addr_override { 4 } else { 8 };
    let addr_value = read_imm(bytes, cursor + 1, addr_bytes)?;
    let addr = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(addr),
        Op::Constant(Constant {
            value: addr_value,
            size: OpSize::I64,
        }),
    ));

    if opcode == 0xA0 || opcode == 0xA1 {
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadMem(LoadMem { addr, size })));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                value,
                size,
            }),
        ));
    } else {
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(value),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rax,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem { addr, value, size }),
        ));
    }

    Ok(1 + addr_bytes)
}

fn decode_mov_r_rm(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    decode_mov_r_rm_with_size(prefixes, bytes, cursor, opcode_guest_pc, stmts, size)
}

fn decode_mov_r_rm_with_size(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    size: OpSize,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (src, 1)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (src, used)
    };

    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: src,
            size,
        }),
    ));
    Ok(1 + used)
}

fn decode_lea(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some()
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.operand_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0x8D));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(0x8D));
    }

    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let size = if prefixes.rex.w {
        OpSize::I64
    } else {
        OpSize::I32
    };
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
    let (addr, actual_used) =
        emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
    debug_assert_eq!(actual_used, used);
    // Address arithmetic wraps at 32 bits even with a 64-bit destination.
    // The 32-bit StoreReg already zero-extends.
    let addr = if prefixes.addr_override && prefixes.rex.w {
        let mask = emit_addr_const(stmts, u64::from(u32::MAX));
        emit_addr_binop(stmts, BinOpKind::And, addr, mask)
    } else {
        addr
    };
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: addr,
            size,
        }),
    ));
    Ok(1 + used)
}

fn decode_mov_ri(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let reg_idx = opcode - 0xB8;
    let reg = map_reg_raw(reg_idx, &prefixes.rex);
    let imm_bytes = size.bit_width() as usize / 8;
    let imm = read_imm(bytes, cursor + 1, imm_bytes)?;
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(r),
        Op::Constant(Constant { value: imm, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg,
            value: r,
            size,
        }),
    ));
    Ok(1 + imm_bytes)
}

fn decode_mov_r8_i8(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let reg = map_reg_raw(opcode - 0xB0, &prefixes.rex);
    let imm = u64::from(*bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?);
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(r),
        Op::Constant(Constant {
            value: imm,
            size: OpSize::I8,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg,
            value: r,
            size: OpSize::I8,
        }),
    ));
    Ok(2)
}

/// Decode an FS/GS immediate store for the system MMU only.
pub fn system_segment_mov_imm64(bytes: &[u8], pc: u64) -> Result<Decoded, crate::DecodeError> {
    let (prefixes, cursor) = crate::prefixes::parse_prefixes(bytes, 0);
    let opcode = *bytes.get(cursor).ok_or(crate::DecodeError::Truncated)?;
    if !matches!(opcode, 0xc6 | 0xc7)
        || !matches!(prefixes.segment, Some(SegmentReg::Fs | SegmentReg::Gs))
        || prefixes.addr_override
        || prefixes.vex.is_some()
        || prefixes.lock
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let mut stmts = Vec::new();
    let opcode_pc = pc.wrapping_add(cursor as u64);
    let len = decode_mov_rm_imm(&prefixes, opcode, bytes, cursor, opcode_pc, &mut stmts)?;
    if cursor + len > 15 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    Ok(Decoded {
        stmts,
        bytes_consumed: cursor + len,
    })
}

fn decode_mov_rm_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = if opcode == 0xC6 {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.reg != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm_offset = cursor + 1 + modrm_bytes;
    let imm_bytes = match (opcode, size) {
        (0xC6, _) => 1,
        (0xC7, OpSize::I16) => 2,
        (0xC7, OpSize::I32 | OpSize::I64) => 4,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let mut imm = read_imm(bytes, imm_offset, imm_bytes)?;
    if opcode == 0xC7 && size == OpSize::I64 {
        imm = i64::from(imm as i32).cast_unsigned();
    }

    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::Constant(Constant { value: imm, size }),
    ));

    if modrm.mod_ == 3 {
        if prefixes.lock || prefixes.segment.is_some() {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        let reg = map_reg(modrm.rm, &prefixes.rex, false);
        stmts.push(Stmt::new(None, Op::StoreReg(StoreReg { reg, value, size })));
    } else {
        let rip_after = opcode_guest_pc.wrapping_add((1 + modrm_bytes + imm_bytes) as u64);
        let (addr, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(used, modrm_bytes);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem { addr, value, size }),
        ));
        return Ok(1 + used + imm_bytes);
    }

    Ok(1 + modrm_bytes + imm_bytes)
}

fn decode_acc_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let is_byte = matches!(
        opcode,
        0x04 | 0x0C | 0x14 | 0x1C | 0x24 | 0x2C | 0x34 | 0x3C | 0xA8
    );
    let size = if is_byte {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let imm_bytes = if is_byte {
        1
    } else if size == OpSize::I16 {
        2
    } else {
        4
    };
    let mut imm = read_imm(bytes, cursor + 1, imm_bytes)?;
    if !is_byte && size == OpSize::I64 {
        imm = i64::from(imm as i32).cast_unsigned();
    }

    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size,
        }),
    ));
    let rhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rhs),
        Op::Constant(Constant { value: imm, size }),
    ));

    match opcode {
        0x3C | 0x3D => {
            push_cmp_flags(stmts, lhs, rhs, size);
        }
        0xA8 | 0xA9 => {
            push_alu_flags(stmts, BinOpKind::And, lhs, rhs, size);
        }
        _ => {
            if matches!(opcode, 0x14 | 0x15 | 0x1C | 0x1D) {
                emit_adc_sbb(
                    stmts,
                    matches!(opcode, 0x1C | 0x1D),
                    lhs,
                    rhs,
                    Gpr::Rax,
                    size,
                );
                return Ok(1 + imm_bytes);
            }
            let op = match opcode {
                0x04 | 0x05 => BinOpKind::Add,
                0x0C | 0x0D => BinOpKind::Or,
                0x24 | 0x25 => BinOpKind::And,
                0x2C | 0x2D => BinOpKind::Sub,
                0x34 | 0x35 => BinOpKind::Xor,
                _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
            };
            let result = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(result),
                Op::BinOp(BinOp { op, lhs, rhs, size }),
            ));
            stmts.push(Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    value: result,
                    size,
                }),
            ));
            push_alu_flags(stmts, op, lhs, rhs, size);
        }
    }

    Ok(1 + imm_bytes)
}

fn decode_binop_rm_r(
    kind: BinOpKind,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    decode_binop_rm_r_with_size(kind, prefixes, bytes, cursor, opcode_guest_pc, stmts, size)
}

fn push_constant_ref(stmts: &mut Vec<Stmt>, value: u64, size: OpSize) -> Ref {
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(r), Op::Constant(Constant { value, size })));
    r
}

fn push_binop_ref(stmts: &mut Vec<Stmt>, op: BinOpKind, lhs: Ref, rhs: Ref, size: OpSize) -> Ref {
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(r), Op::BinOp(BinOp { op, lhs, rhs, size })));
    r
}

fn push_compare_ref(stmts: &mut Vec<Stmt>, cc: CondCode, lhs: Ref, rhs: Ref, size: OpSize) -> Ref {
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(r),
        Op::Compare(Compare { cc, lhs, rhs, size }),
    ));
    r
}

fn emit_sigfpe_if(stmts: &mut Vec<Stmt>, condition: Ref) {
    stmts.push(Stmt::new(
        None,
        Op::TrapIf(TrapIf {
            condition,
            kind: TrapKind::Sigfpe,
        }),
    ));
}

fn emit_divisor_zero_trap(stmts: &mut Vec<Stmt>, divisor: Ref) {
    let zero = push_constant_ref(stmts, 0, OpSize::I64);
    let is_zero = push_compare_ref(stmts, CondCode::Eq, divisor, zero, OpSize::I64);
    emit_sigfpe_if(stmts, is_zero);
}

fn emit_div_quotient_overflow_trap(
    stmts: &mut Vec<Stmt>,
    quotient: Ref,
    out_size: OpSize,
    is_signed: bool,
) {
    let bits = out_size.bit_width();
    if is_signed {
        let max = (1u64 << (bits - 1)) - 1;
        let min = (!0u64 << bits) | (1u64 << (bits - 1));
        let min_ref = push_constant_ref(stmts, min, OpSize::I64);
        let max_ref = push_constant_ref(stmts, max, OpSize::I64);
        let below_min = push_compare_ref(stmts, CondCode::Slt, quotient, min_ref, OpSize::I64);
        let above_max = push_compare_ref(stmts, CondCode::Sgt, quotient, max_ref, OpSize::I64);
        let overflow = push_binop_ref(stmts, BinOpKind::Or, below_min, above_max, OpSize::I8);
        emit_sigfpe_if(stmts, overflow);
    } else {
        let max = if bits == 64 {
            u64::MAX
        } else {
            (1u64 << bits) - 1
        };
        let max_ref = push_constant_ref(stmts, max, OpSize::I64);
        let overflow = push_compare_ref(stmts, CondCode::Ugt, quotient, max_ref, OpSize::I64);
        emit_sigfpe_if(stmts, overflow);
    }
}

fn push_low_bit_ref(stmts: &mut Vec<Stmt>, value: Ref, size: OpSize) -> Ref {
    let one = push_constant_ref(stmts, 1, size);
    push_binop_ref(stmts, BinOpKind::And, value, one, size)
}

fn push_shifted_bit_ref(stmts: &mut Vec<Stmt>, value: Ref, shift: u64, size: OpSize) -> Ref {
    let shift = push_constant_ref(stmts, shift, size);
    let shifted = push_binop_ref(stmts, BinOpKind::Shr, value, shift, size);
    push_low_bit_ref(stmts, shifted, size)
}

fn push_even_parity_low_byte_ref(stmts: &mut Vec<Stmt>, value: Ref, size: OpSize) -> Ref {
    let byte_mask = push_constant_ref(stmts, 0xff, size);
    let byte = push_binop_ref(stmts, BinOpKind::And, value, byte_mask, size);
    let shr4 = {
        let shift = push_constant_ref(stmts, 4, size);
        push_binop_ref(stmts, BinOpKind::Shr, byte, shift, size)
    };
    let fold4 = push_binop_ref(stmts, BinOpKind::Xor, byte, shr4, size);
    let shr2 = {
        let shift = push_constant_ref(stmts, 2, size);
        push_binop_ref(stmts, BinOpKind::Shr, fold4, shift, size)
    };
    let fold2 = push_binop_ref(stmts, BinOpKind::Xor, fold4, shr2, size);
    let shr1 = {
        let shift = push_constant_ref(stmts, 1, size);
        push_binop_ref(stmts, BinOpKind::Shr, fold2, shift, size)
    };
    let fold1 = push_binop_ref(stmts, BinOpKind::Xor, fold2, shr1, size);
    let odd_parity = push_low_bit_ref(stmts, fold1, size);
    let one = push_constant_ref(stmts, 1, size);
    push_binop_ref(stmts, BinOpKind::Xor, odd_parity, one, size)
}

fn push_aux_flag_ref(stmts: &mut Vec<Stmt>, lhs: Ref, rhs: Ref, result: Ref, size: OpSize) -> Ref {
    let lhs_xor_rhs = push_binop_ref(stmts, BinOpKind::Xor, lhs, rhs, size);
    let carry_nibble = push_binop_ref(stmts, BinOpKind::Xor, lhs_xor_rhs, result, size);
    push_shifted_bit_ref(stmts, carry_nibble, 4, size)
}

fn push_pf_af_for_alu(
    stmts: &mut Vec<Stmt>,
    kind: BinOpKind,
    lhs: Ref,
    rhs: Ref,
    result: Ref,
    size: OpSize,
) -> (Option<Ref>, Option<Ref>) {
    let pf = Some(push_even_parity_low_byte_ref(stmts, result, size));
    let af = match kind {
        BinOpKind::Add | BinOpKind::Sub => Some(push_aux_flag_ref(stmts, lhs, rhs, result, size)),
        BinOpKind::And | BinOpKind::Or | BinOpKind::Xor => None,
        _ => None,
    };
    (pf, af)
}

fn push_adc_sbb_rflags_bits(
    stmts: &mut Vec<Stmt>,
    is_sbb: bool,
    lhs: Ref,
    rhs: Ref,
    result: Ref,
    size: OpSize,
) {
    let zero = push_constant_ref(stmts, 0, size);
    let zf = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zf),
        Op::Compare(Compare {
            cc: CondCode::Eq,
            lhs: result,
            rhs: zero,
            size,
        }),
    ));
    let sign_shift = u64::from(size.bit_width() - 1);
    let pf = push_even_parity_low_byte_ref(stmts, result, size);
    let af = push_aux_flag_ref(stmts, lhs, rhs, result, size);
    let sf = push_shifted_bit_ref(stmts, result, sign_shift, size);

    let overflow_word = if is_sbb {
        let lhs_xor_rhs = push_binop_ref(stmts, BinOpKind::Xor, lhs, rhs, size);
        let lhs_xor_result = push_binop_ref(stmts, BinOpKind::Xor, lhs, result, size);
        push_binop_ref(stmts, BinOpKind::And, lhs_xor_rhs, lhs_xor_result, size)
    } else {
        let lhs_xor_result = push_binop_ref(stmts, BinOpKind::Xor, lhs, result, size);
        let rhs_xor_result = push_binop_ref(stmts, BinOpKind::Xor, rhs, result, size);
        push_binop_ref(stmts, BinOpKind::And, lhs_xor_result, rhs_xor_result, size)
    };
    let of = push_shifted_bit_ref(stmts, overflow_word, sign_shift, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreRflagsFromBits(StoreRflagsFromBits {
            pf: Some(pf),
            af: Some(af),
            zf,
            sf,
            of,
        }),
    ));
}

/// Emit `dst = lhs (+|-) rhs (+|-) CF` with real carry: read the persistent CF,
/// chain two adds/subs, OR the two carry/borrow-outs into the new CF, and store
/// the new CF. Returns the arithmetic result; the caller stores it to the real
/// destination. `is_sbb` selects subtract-with-borrow.
fn emit_adc_sbb_value(
    stmts: &mut Vec<Stmt>,
    is_sbb: bool,
    lhs: Ref,
    rhs: Ref,
    size: OpSize,
) -> Ref {
    let op = if is_sbb {
        BinOpKind::Sub
    } else {
        BinOpKind::Add
    };
    let cf = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(cf), Op::LoadCarry(LoadCarry)));
    // first stage: lhs (+|-) rhs, capture carry/borrow-out c1.
    let t = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(t), Op::BinOp(BinOp { op, lhs, rhs, size })));
    let wf1 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(wf1),
        Op::WriteFlags(WriteFlags { op, lhs, rhs, size }),
    ));
    let c1 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(c1),
        Op::ReadCarryOut(ReadCarryOut {
            flags: wf1,
            from_sub: is_sbb,
        }),
    ));
    // second stage: t (+|-) cf, capture carry/borrow-out c2.
    let res = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(res),
        Op::BinOp(BinOp {
            op,
            lhs: t,
            rhs: cf,
            size,
        }),
    ));
    let wf2 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(wf2),
        Op::WriteFlags(WriteFlags {
            op,
            lhs: t,
            rhs: cf,
            size,
        }),
    ));
    let c2 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(c2),
        Op::ReadCarryOut(ReadCarryOut {
            flags: wf2,
            from_sub: is_sbb,
        }),
    ));
    let new_cf = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_cf),
        Op::BinOp(BinOp {
            op: BinOpKind::Or,
            lhs: c1,
            rhs: c2,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreCarry(StoreCarry { value: new_cf }),
    ));
    // The destination must be published before the expanded PF/AF/ZF/SF/OF
    // graph allocates more SSA refs. The current migration backend maps refs
    // through a bounded register ring, so delaying StoreReg/StoreMem can let a
    // later flag constant overwrite the arithmetic result's physical register.
    res
}

/// Emit `dst_reg = lhs (+|-) rhs (+|-) CF` with real carry.
fn emit_adc_sbb(
    stmts: &mut Vec<Stmt>,
    is_sbb: bool,
    lhs: Ref,
    rhs: Ref,
    dst_reg: Gpr,
    size: OpSize,
) {
    let res = emit_adc_sbb_value(stmts, is_sbb, lhs, rhs, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: res,
            size,
        }),
    ));
    push_adc_sbb_rflags_bits(stmts, is_sbb, lhs, rhs, res, size);
}

/// ADC/SBB r/m, r with real carry for both register and memory destinations.
fn decode_adc_sbb_rm_r(
    is_sbb: bool,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    size: OpSize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let src_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadReg(LoadReg { reg: src_reg, size }),
    ));

    if modrm.mod_ == 3 {
        let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let dst = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(dst),
            Op::LoadReg(LoadReg { reg: dst_reg, size }),
        ));
        emit_adc_sbb(stmts, is_sbb, dst, src, dst_reg, size);
        Ok(2)
    } else {
        let len = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + len as u64);
        let (addr_ref, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        let dst = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(dst),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        let result = emit_adc_sbb_value(stmts, is_sbb, dst, src, size);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr: addr_ref,
                value: result,
                size,
            }),
        ));
        push_adc_sbb_rflags_bits(stmts, is_sbb, dst, src, result, size);
        Ok(1 + used)
    }
}

fn rflags_carry_mode_for_alu(kind: BinOpKind) -> Option<RflagsCarryMode> {
    match kind {
        BinOpKind::Add => Some(RflagsCarryMode::ArmCarry),
        BinOpKind::Sub => Some(RflagsCarryMode::InvertArmCarry),
        BinOpKind::And | BinOpKind::Or | BinOpKind::Xor => Some(RflagsCarryMode::Clear),
        _ => None,
    }
}

fn push_store_rflags_from_nzcv(
    stmts: &mut Vec<Stmt>,
    carry: RflagsCarryMode,
    pf: Option<Ref>,
    af: Option<Ref>,
) {
    stmts.push(Stmt::new(
        None,
        Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv { carry, pf, af }),
    ));
}

fn push_cmp_flags(stmts: &mut Vec<Stmt>, lhs: Ref, rhs: Ref, size: OpSize) -> Ref {
    let result = push_binop_ref(stmts, BinOpKind::Sub, lhs, rhs, size);
    // Publish NZCV while lhs/rhs still occupy their original physical slots.
    // The PF/AF graph below uses non-flag-setting operations, so NZCV remains
    // valid until StoreRflagsFromNzcv serializes it to the guest frame.
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags { lhs, rhs, size }),
    ));
    let (pf, af) = push_pf_af_for_alu(stmts, BinOpKind::Sub, lhs, rhs, result, size);
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::InvertArmCarry, pf, af);
    flags
}

/// Append the implicit NZCV flag write for a flag-setting ALU op and publish
/// the RFLAGS subset. Publish NZCV while lhs/rhs still occupy their original
/// physical slots; the PF/AF graph uses non-flag-setting operations and cannot
/// disturb it before `StoreRflagsFromNzcv` serializes the result.
fn push_alu_flags(stmts: &mut Vec<Stmt>, kind: BinOpKind, lhs: Ref, rhs: Ref, size: OpSize) {
    if let Some(carry) = rflags_carry_mode_for_alu(kind) {
        let result = push_binop_ref(stmts, kind, lhs, rhs, size);
        stmts.push(Stmt::new(
            None,
            Op::AluFlags(AluFlags {
                op: kind,
                lhs,
                rhs,
                size,
            }),
        ));
        let (pf, af) = push_pf_af_for_alu(stmts, kind, lhs, rhs, result, size);
        push_store_rflags_from_nzcv(stmts, carry, pf, af);
    }
}

fn decode_binop_rm_r_with_size(
    kind: BinOpKind,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    size: OpSize,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let rhs_ref = alloc_ref(stmts);
    let rhs_reg = map_reg(modrm.reg, &prefixes.rex, true);
    stmts.push(Stmt::new(
        Some(rhs_ref),
        Op::LoadReg(LoadReg { reg: rhs_reg, size }),
    ));
    if modrm.mod_ == 3 {
        let lhs_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let lhs_ref = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(lhs_ref),
            Op::LoadReg(LoadReg { reg: lhs_reg, size }),
        ));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: kind,
                lhs: lhs_ref,
                rhs: rhs_ref,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: lhs_reg,
                value: result,
                size,
            }),
        ));
        // x86 ADD/SUB/AND set SF/ZF/OF/CF; emit the flag write for a following Jcc.
        push_alu_flags(stmts, kind, lhs_ref, rhs_ref, size);
        Ok(2)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let mem_val = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(mem_val),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: kind,
                lhs: mem_val,
                rhs: rhs_ref,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr: addr_ref,
                value: result,
                size,
            }),
        ));
        push_alu_flags(stmts, kind, mem_val, rhs_ref, size);
        Ok(1 + used)
    }
}

fn decode_binop_r_rm(
    kind: BinOpKind,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    decode_binop_r_rm_with_size(kind, prefixes, bytes, cursor, opcode_guest_pc, stmts, size)
}

/// ADC/SBB r, r/m. Both register and memory sources use real carry because the
/// destination is always a register.
fn decode_adc_sbb_r_rm(
    is_sbb: bool,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    size: OpSize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let dst = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(dst),
        Op::LoadReg(LoadReg { reg: dst_reg, size }),
    ));

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (src, 1)
    } else {
        let len = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + len as u64);
        let (addr_ref, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (src, used)
    };

    emit_adc_sbb(stmts, is_sbb, dst, src, dst_reg, size);
    Ok(1 + used)
}

fn decode_binop_r_rm_with_size(
    kind: BinOpKind,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    size: OpSize,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let dst_val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(dst_val),
        Op::LoadReg(LoadReg { reg: dst_reg, size }),
    ));

    let (rhs, used) = if modrm.mod_ == 3 {
        let rhs_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: rhs_reg, size }),
        ));
        (r, 1)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (r, used)
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::BinOp(BinOp {
            op: kind,
            lhs: dst_val,
            rhs,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    push_alu_flags(stmts, kind, dst_val, rhs, size);
    Ok(1 + used)
}

fn decode_xadd(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = if opcode == 0xC0 {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if let Some(segment) = prefixes.segment {
        if modrm.mod_ == 3
            || prefixes.addr_override
            || !matches!(segment, SegmentReg::Fs | SegmentReg::Gs)
        {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
    }
    let src_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadReg(LoadReg { reg: src_reg, size }),
    ));

    if modrm.mod_ == 3 {
        if prefixes.lock {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let dst = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(dst),
            Op::LoadReg(LoadReg { reg: dst_reg, size }),
        ));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: BinOpKind::Add,
                lhs: dst,
                rhs: src,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: src_reg,
                value: dst,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: dst_reg,
                value: result,
                size,
            }),
        ));
        push_alu_flags(stmts, BinOpKind::Add, dst, src, size);
        Ok(2)
    } else {
        let len = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let next = opcode_guest_pc.wrapping_add(2 + len as u64);
        let (addr, used) = emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, next, stmts)?;
        if prefixes.lock {
            let old = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(old),
                Op::AtomicXadd(AtomicXadd {
                    addr,
                    value: src,
                    size,
                }),
            ));
            stmts.push(Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: src_reg,
                    value: old,
                    size,
                }),
            ));
            push_alu_flags(stmts, BinOpKind::Add, old, src, size);
            return Ok(1 + used);
        }
        let dst = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(dst), Op::LoadMem(LoadMem { addr, size })));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: BinOpKind::Add,
                lhs: dst,
                rhs: src,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: src_reg,
                value: dst,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: result,
                size,
            }),
        ));
        push_alu_flags(stmts, BinOpKind::Add, dst, src, size);
        Ok(1 + used)
    }
}

/// CMPXCHG r/m8, r8 (0F B0) and r/m, r (0F B1).
///
/// CMPXCHG r/m8, r8 (0F B0) and r/m, r (0F B1).
///
/// Semantics (mirrors `decode_cmpxchg_rm_r` in the C++ reference):
///   if RAX == dst: dst = src (ZF=1) else RAX = dst (ZF=0)
/// On success the accumulator is NOT written; failure writes the accumulator:
/// r/m8/r/m16 write AL/AX only; r/m32/64 write the full RAX (I32 zero-extends).
/// The accumulator writeback is emitted FIRST, then the destination, so that
/// when the r/m operand aliases RAX (e.g. `cmpxchg rax, rcx`) the compare
/// always succeeds and the dst write wins (SDM accumulator-then-DEST order).
///
/// Memory forms share AtomicCmpxchg, with or without LOCK.
fn decode_cmpxchg(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    // Prefix guards mirroring the C++ dispatch: REP forms are invalid, and
    // REX.W combined with the 0x66 operand-size override is invalid.
    if matches!(prefixes.rep, Some(0xF2 | 0xF3)) {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    if prefixes.rex.w && prefixes.operand_override {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let size = if opcode == 0xB0 {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if prefixes.lock && modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let src_reg = map_reg(modrm.reg, &prefixes.rex, true);

    // ref_acc = RAX at the operand size (the comparison operand).
    let acc = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(acc),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size,
        }),
    ));
    // For I32/I64, capture the full RAX so the failure writeback preserves the
    // upper bits on success and zero-extends on a 32-bit failure. I8/I16 write
    // only AL/AX.
    let rax_full = if matches!(size, OpSize::I8 | OpSize::I16) {
        None
    } else {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
            }),
        ));
        Some(r)
    };

    // ref_src = explicit register operand (ModRM.reg).
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(src),
        Op::LoadReg(LoadReg { reg: src_reg, size }),
    ));

    let (dst, dst_reg, used) = if modrm.mod_ == 3 {
        // ref_dst = register-direct destination (ModRM.rm).
        let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let dst = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(dst),
            Op::LoadReg(LoadReg { reg: dst_reg, size }),
        ));
        (dst, Some(dst_reg), 1)
    } else {
        let len = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(2 + len as u64);
        let (addr, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        let dst = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(dst),
            Op::AtomicCmpxchg(AtomicCmpxchg {
                addr,
                expected: acc,
                new_value: src,
                size,
            }),
        ));
        (dst, None, used)
    };

    // ZF = (acc == dst). The Rust lowerer requires CmpFlags to carry a result
    // ref (unlike the C++ nullopt); the following Selects read NZCV by cc.
    let cmp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(cmp),
        Op::CmpFlags(CmpFlags {
            lhs: acc,
            rhs: dst,
            size,
        }),
    ));

    // Register destinations still need an explicit DEST write. Memory
    // destinations were already updated atomically by AtomicCmpxchg.
    let new_dst = if dst_reg.is_some() {
        let new_dst = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(new_dst),
            Op::Select(Select {
                cc: CondCode::Eq,
                true_value: src,
                false_value: dst,
                size,
            }),
        ));
        Some(new_dst)
    } else {
        None
    };
    // Accumulator writeback value: success keeps the accumulator, failure
    // captures dst. I8/I16 write AL/AX only; I32/I64 select into the full RAX.
    // Both Selects read the single CmpFlags' NZCV (one-cmp-two-select, as in the
    // C++ reference); the first Select lowers to `b.cond`+`mov`, neither of which
    // clobbers NZCV, so the second Select still sees the correct flags.
    let new_rax = alloc_ref(stmts);
    let (rax_keep, rax_size) = if matches!(size, OpSize::I8 | OpSize::I16) {
        (acc, size)
    } else {
        (rax_full.expect("rax_full loaded for non-I16"), OpSize::I64)
    };
    stmts.push(Stmt::new(
        Some(new_rax),
        Op::Select(Select {
            cc: CondCode::Eq,
            true_value: rax_keep,
            false_value: dst,
            size: rax_size,
        }),
    ));

    // For register destinations, accumulator writeback comes FIRST, then DEST
    // (matters when rm aliases RAX). Memory destinations were already handled
    // by AtomicCmpxchg above.
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: new_rax,
            size: rax_size,
        }),
    ));
    if let Some(dst_reg) = dst_reg {
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: dst_reg,
                value: new_dst.expect("register destination has selected value"),
                size,
            }),
        ));
    }
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::InvertArmCarry, None, None);
    Ok(1 + used)
}

/// CMPXCHG8B m64 (0F C7 /1 without REX.W) and CMPXCHG16B m128 (REX.W).
///
/// Compares EDX:EAX against the 64-bit memory value, atomically stores ECX:EBX
/// on success, and loads the memory value into EDX:EAX on failure. REX.W
/// compares RDX:RAX against the 128-bit memory value and atomically stores
/// RCX:RBX on success.
fn decode_cmpxchg8b16b(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.operand_override || prefixes.rep.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.reg != 1 || modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let rip_after = opcode_guest_pc.wrapping_add(1 + modrm_bytes as u64);
    let (addr, used) =
        emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
    debug_assert_eq!(used, modrm_bytes);

    if prefixes.rex.w {
        let rax = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rax),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
            }),
        ));
        let rdx = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rdx),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rdx,
                size: OpSize::I64,
            }),
        ));
        let rbx = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rbx),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rbx,
                size: OpSize::I64,
            }),
        ));
        let rcx = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rcx),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rcx,
                size: OpSize::I64,
            }),
        ));

        let old_low = alloc_ref(stmts);
        let old_high = old_low
            .checked_add(1)
            .expect("one decoded instruction cannot exhaust IR references");
        stmts.push(Stmt::new(
            Some(old_low),
            Op::AtomicCmpxchgPair(AtomicCmpxchgPair {
                addr,
                expected_low: rax,
                expected_high: rdx,
                new_low: rbx,
                new_high: rcx,
                old_high,
            }),
        ));

        let low_eq = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(low_eq),
            Op::Compare(Compare {
                cc: CondCode::Eq,
                lhs: old_low,
                rhs: rax,
                size: OpSize::I64,
            }),
        ));
        let high_eq = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(high_eq),
            Op::Compare(Compare {
                cc: CondCode::Eq,
                lhs: old_high,
                rhs: rdx,
                size: OpSize::I64,
            }),
        ));
        let pair_eq = push_binop_ref(stmts, BinOpKind::And, low_eq, high_eq, OpSize::I64);
        let one = push_constant_ref(stmts, 1, OpSize::I64);
        let cmp = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(cmp),
            Op::CmpFlags(CmpFlags {
                lhs: pair_eq,
                rhs: one,
                size: OpSize::I64,
            }),
        ));

        let new_rax = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(new_rax),
            Op::Select(Select {
                cc: CondCode::Eq,
                true_value: rax,
                false_value: old_low,
                size: OpSize::I64,
            }),
        ));
        let new_rdx = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(new_rdx),
            Op::Select(Select {
                cc: CondCode::Eq,
                true_value: rdx,
                false_value: old_high,
                size: OpSize::I64,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                value: new_rax,
                size: OpSize::I64,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rdx,
                value: new_rdx,
                size: OpSize::I64,
            }),
        ));
        push_store_rflags_from_nzcv(stmts, RflagsCarryMode::Preserve, None, None);
        return Ok(1 + used);
    }

    let c32 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(c32),
        Op::Constant(Constant {
            value: 32,
            size: OpSize::I64,
        }),
    ));

    let eax = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(eax),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size: OpSize::I32,
        }),
    ));
    let edx = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(edx),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rdx,
            size: OpSize::I32,
        }),
    ));
    let ebx = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(ebx),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rbx,
            size: OpSize::I32,
        }),
    ));
    let ecx = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(ecx),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rcx,
            size: OpSize::I32,
        }),
    ));
    let rax_full = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rax_full),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size: OpSize::I64,
        }),
    ));
    let rdx_full = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rdx_full),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rdx,
            size: OpSize::I64,
        }),
    ));

    let cmp_hi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(cmp_hi),
        Op::BinOp(BinOp {
            op: BinOpKind::Shl,
            lhs: edx,
            rhs: c32,
            size: OpSize::I64,
        }),
    ));
    let cmp_val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(cmp_val),
        Op::BinOp(BinOp {
            op: BinOpKind::Or,
            lhs: cmp_hi,
            rhs: eax,
            size: OpSize::I64,
        }),
    ));
    let new_hi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_hi),
        Op::BinOp(BinOp {
            op: BinOpKind::Shl,
            lhs: ecx,
            rhs: c32,
            size: OpSize::I64,
        }),
    ));
    let new_val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_val),
        Op::BinOp(BinOp {
            op: BinOpKind::Or,
            lhs: new_hi,
            rhs: ebx,
            size: OpSize::I64,
        }),
    ));

    let old_mem = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(old_mem),
        Op::AtomicCmpxchg(AtomicCmpxchg {
            addr,
            expected: cmp_val,
            new_value: new_val,
            size: OpSize::I64,
        }),
    ));
    let cmp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(cmp),
        Op::CmpFlags(CmpFlags {
            lhs: cmp_val,
            rhs: old_mem,
            size: OpSize::I64,
        }),
    ));

    let mem_lo = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(mem_lo),
        Op::Truncate(Truncate {
            value: old_mem,
            to_size: OpSize::I32,
        }),
    ));
    let mem_hi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(mem_hi),
        Op::BinOp(BinOp {
            op: BinOpKind::Shr,
            lhs: old_mem,
            rhs: c32,
            size: OpSize::I64,
        }),
    ));
    let new_rax = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_rax),
        Op::Select(Select {
            cc: CondCode::Eq,
            true_value: rax_full,
            false_value: mem_lo,
            size: OpSize::I64,
        }),
    ));
    let new_rdx = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(new_rdx),
        Op::Select(Select {
            cc: CondCode::Eq,
            true_value: rdx_full,
            false_value: mem_hi,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: new_rax,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: new_rdx,
            size: OpSize::I64,
        }),
    ));
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::Preserve, None, None);
    Ok(1 + used)
}

fn decode_movnti(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let src_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadReg(LoadReg { reg: src_reg, size }),
    ));
    let (addr, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
    stmts.push(Stmt::new(
        None,
        Op::StoreMem(StoreMem { addr, value, size }),
    ));
    Ok(1 + used)
}

#[allow(clippy::too_many_lines)]
fn decode_alu_rm_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = if opcode == 0x80 {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let kind = match modrm.reg {
        1 => Some(BinOpKind::Or),
        4 => Some(BinOpKind::And),
        6 => Some(BinOpKind::Xor),
        0 | 2 => Some(BinOpKind::Add),
        3 | 5 => Some(BinOpKind::Sub),
        7 => None,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm_offset = cursor + 1 + modrm_bytes;
    let imm_bytes = match opcode {
        0x80 | 0x83 => 1,
        0x81 if size == OpSize::I16 => 2,
        0x81 => 4,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let mut imm = if opcode == 0x83 {
        i64::from(*bytes.get(imm_offset).ok_or(crate::DecodeError::Truncated)? as i8)
            .cast_unsigned()
    } else {
        read_imm(bytes, imm_offset, imm_bytes)?
    };
    if opcode == 0x81 && size == OpSize::I64 {
        imm = i64::from(imm as i32).cast_unsigned();
    }
    let imm_ref = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(imm_ref),
        Op::Constant(Constant { value: imm, size }),
    ));

    if modrm.mod_ == 3 {
        let lhs_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let lhs_ref = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(lhs_ref),
            Op::LoadReg(LoadReg { reg: lhs_reg, size }),
        ));
        if kind.is_none() {
            push_cmp_flags(stmts, lhs_ref, imm_ref, size);
            return Ok(1 + modrm_bytes + imm_bytes);
        }
        if matches!(modrm.reg, 2 | 3) {
            emit_adc_sbb(stmts, modrm.reg == 3, lhs_ref, imm_ref, lhs_reg, size);
            return Ok(1 + modrm_bytes + imm_bytes);
        }
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: kind.expect("non-CMP Group 1 op has BinOpKind"),
                lhs: lhs_ref,
                rhs: imm_ref,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: lhs_reg,
                value: result,
                size,
            }),
        ));
        push_alu_flags(
            stmts,
            kind.expect("non-CMP Group 1 op has BinOpKind"),
            lhs_ref,
            imm_ref,
            size,
        );
    } else {
        let rip_after = opcode_guest_pc.wrapping_add(1 + modrm_bytes as u64 + imm_bytes as u64);
        let (addr_ref, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(used, modrm_bytes);
        let mem_val = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(mem_val),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        if kind.is_none() {
            push_cmp_flags(stmts, mem_val, imm_ref, size);
            return Ok(1 + modrm_bytes + imm_bytes);
        }
        if matches!(modrm.reg, 2 | 3) {
            let is_sbb = modrm.reg == 3;
            let result = emit_adc_sbb_value(stmts, is_sbb, mem_val, imm_ref, size);
            stmts.push(Stmt::new(
                None,
                Op::StoreMem(StoreMem {
                    addr: addr_ref,
                    value: result,
                    size,
                }),
            ));
            push_adc_sbb_rflags_bits(stmts, is_sbb, mem_val, imm_ref, result, size);
            return Ok(1 + modrm_bytes + imm_bytes);
        }
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op: kind.expect("non-CMP Group 1 op has BinOpKind"),
                lhs: mem_val,
                rhs: imm_ref,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr: addr_ref,
                value: result,
                size,
            }),
        ));
        push_alu_flags(
            stmts,
            kind.expect("non-CMP Group 1 op has BinOpKind"),
            mem_val,
            imm_ref,
            size,
        );
    }
    Ok(1 + modrm_bytes + imm_bytes)
}

/// RCL/RCR by 1 through the persistent carry. RCL: `dst = (dst << 1) | CF`, new
/// CF = old MSB. RCR: `dst = (dst >> 1) | (CF << (w-1))`, new CF = old LSB.
fn emit_rcl_rcr_by1(stmts: &mut Vec<Stmt>, is_rcr: bool, dst_reg: Gpr, size: OpSize) {
    let width_minus_1 = u64::from(size.bit_width() - 1);
    let cf = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(cf), Op::LoadCarry(LoadCarry)));
    let dst = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(dst),
        Op::LoadReg(LoadReg { reg: dst_reg, size }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant { value: 1, size }),
    ));
    let wm1 = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(wm1),
        Op::Constant(Constant {
            value: width_minus_1,
            size,
        }),
    ));

    let push_bin = |stmts: &mut Vec<Stmt>, op, lhs, rhs| {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(r), Op::BinOp(BinOp { op, lhs, rhs, size })));
        r
    };

    let (new_dst, new_cf) = if is_rcr {
        let new_cf = push_bin(stmts, BinOpKind::And, dst, one);
        let shifted = push_bin(stmts, BinOpKind::Shr, dst, one);
        let cf_top = push_bin(stmts, BinOpKind::Shl, cf, wm1);
        let new_dst = push_bin(stmts, BinOpKind::Or, shifted, cf_top);
        (new_dst, new_cf)
    } else {
        let top = push_bin(stmts, BinOpKind::Shr, dst, wm1);
        let new_cf = push_bin(stmts, BinOpKind::And, top, one);
        let shifted = push_bin(stmts, BinOpKind::Shl, dst, one);
        let new_dst = push_bin(stmts, BinOpKind::Or, shifted, cf);
        (new_dst, new_cf)
    };
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: new_dst,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreCarry(StoreCarry { value: new_cf }),
    ));
}

/// RCL/RCR register-direct through the persistent carry using a pre-materialized count.
/// This expands the 65-bit rotate-through-carry into lowerer-supported scalar ops:
///
/// RCL: new_dst = (dst << n) | (CF << (n - 1)) | (dst >> (65 - n))
///      new_CF  = (dst >> (64 - n)) & 1
/// RCR: new_dst = (dst >> n) | (CF << (64 - n)) | (dst << (65 - n))
///      new_CF  = (dst >> (n - 1)) & 1
///
/// The actual ring width is `operand_width + 1`, so the formulas use
/// `width + 1 - n`; the 64-bit spelling above is the common case. `n` is the
/// x86-masked count modulo that ring width. A zero count leaves both
/// destination and carry unchanged.
fn emit_rcl_rcr_value_count(
    stmts: &mut Vec<Stmt>,
    is_rcr: bool,
    dst: Ref,
    raw_count: Ref,
    size: OpSize,
) -> (Ref, Ref) {
    let width = u64::from(size.bit_width());
    let count_mask = if size == OpSize::I64 { 0x3f } else { 0x1f };
    let rotate_width_value = width + 1;
    let push_const = |stmts: &mut Vec<Stmt>, value| {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(r), Op::Constant(Constant { value, size })));
        r
    };
    let push_bin = |stmts: &mut Vec<Stmt>, op, lhs, rhs| {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(r), Op::BinOp(BinOp { op, lhs, rhs, size })));
        r
    };
    let push_cmp = |stmts: &mut Vec<Stmt>, lhs, rhs| {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::CmpFlags(CmpFlags { lhs, rhs, size }),
        ));
        r
    };
    let push_select = |stmts: &mut Vec<Stmt>, cc, true_value, false_value| {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::Select(Select {
                cc,
                true_value,
                false_value,
                size,
            }),
        ));
        r
    };

    let cf = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(cf), Op::LoadCarry(LoadCarry)));
    let zero = push_const(stmts, 0);
    let one = push_const(stmts, 1);
    let mask = push_const(stmts, count_mask);
    let width = push_const(stmts, width);
    let rotate_width = push_const(stmts, rotate_width_value);
    let masked_count = push_bin(stmts, BinOpKind::And, raw_count, mask);
    let count = push_bin(stmts, BinOpKind::UMod, masked_count, rotate_width);
    let count_minus_one = push_bin(stmts, BinOpKind::Sub, count, one);
    let width_minus_count = push_bin(stmts, BinOpKind::Sub, width, count);
    let rotate_width_minus_count = push_bin(stmts, BinOpKind::Sub, rotate_width, count);

    let (rotated_dst, rotated_cf) = if is_rcr {
        let shifted = push_bin(stmts, BinOpKind::Shr, dst, count);
        let cf_top = push_bin(stmts, BinOpKind::Shl, cf, width_minus_count);
        let wrap_candidate = push_bin(stmts, BinOpKind::Shl, dst, rotate_width_minus_count);
        push_cmp(stmts, count, one);
        let wrap = push_select(stmts, CondCode::Eq, zero, wrap_candidate);
        let dst_with_cf = push_bin(stmts, BinOpKind::Or, shifted, cf_top);
        let rotated_dst = push_bin(stmts, BinOpKind::Or, dst_with_cf, wrap);
        let cf_candidate_shifted = push_bin(stmts, BinOpKind::Shr, dst, count_minus_one);
        let rotated_cf = push_bin(stmts, BinOpKind::And, cf_candidate_shifted, one);
        (rotated_dst, rotated_cf)
    } else {
        let shifted = push_bin(stmts, BinOpKind::Shl, dst, count);
        let cf_insert = push_bin(stmts, BinOpKind::Shl, cf, count_minus_one);
        let wrap_candidate = push_bin(stmts, BinOpKind::Shr, dst, rotate_width_minus_count);
        push_cmp(stmts, count, one);
        let wrap = push_select(stmts, CondCode::Eq, zero, wrap_candidate);
        let dst_with_cf = push_bin(stmts, BinOpKind::Or, shifted, cf_insert);
        let rotated_dst = push_bin(stmts, BinOpKind::Or, dst_with_cf, wrap);
        let cf_candidate_shifted = push_bin(stmts, BinOpKind::Shr, dst, width_minus_count);
        let rotated_cf = push_bin(stmts, BinOpKind::And, cf_candidate_shifted, one);
        (rotated_dst, rotated_cf)
    };

    push_cmp(stmts, count, zero);
    let final_dst = push_select(stmts, CondCode::Eq, dst, rotated_dst);
    let final_cf = push_select(stmts, CondCode::Eq, cf, rotated_cf);

    (final_dst, final_cf)
}

fn emit_rcl_rcr_reg_count(
    stmts: &mut Vec<Stmt>,
    is_rcr: bool,
    dst_reg: Gpr,
    raw_count: Ref,
    size: OpSize,
) {
    let dst = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(dst),
        Op::LoadReg(LoadReg { reg: dst_reg, size }),
    ));
    let (final_dst, final_cf) = emit_rcl_rcr_value_count(stmts, is_rcr, dst, raw_count, size);
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: final_dst,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreCarry(StoreCarry { value: final_cf }),
    ));
}

fn emit_rcl_rcr_cl(stmts: &mut Vec<Stmt>, is_rcr: bool, dst_reg: Gpr, size: OpSize) {
    let raw_count = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(raw_count),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rcx,
            size: OpSize::I8,
        }),
    ));
    emit_rcl_rcr_reg_count(stmts, is_rcr, dst_reg, raw_count, size);
}

fn emit_rcl_rcr_imm(stmts: &mut Vec<Stmt>, is_rcr: bool, dst_reg: Gpr, imm: u8, size: OpSize) {
    let raw_count = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(raw_count),
        Op::Constant(Constant {
            value: u64::from(imm),
            size: OpSize::I8,
        }),
    ));
    emit_rcl_rcr_reg_count(stmts, is_rcr, dst_reg, raw_count, size);
}

fn emit_shl64_cl_flags(stmts: &mut Vec<Stmt>, value: Ref, cl: Ref, result: Ref) {
    let size = OpSize::I64;
    let mask = push_constant_ref(stmts, 63, size);
    let count = push_binop_ref(stmts, BinOpKind::And, cl, mask, size);
    let zero = push_constant_ref(stmts, 0, size);
    let one = push_constant_ref(stmts, 1, size);
    // The last bit shifted out is at (-count) mod 64. Ignore it for count zero.
    let neg = push_binop_ref(stmts, BinOpKind::Sub, zero, count, size);
    let bit = push_binop_ref(stmts, BinOpKind::And, neg, mask, size);
    let out = push_binop_ref(stmts, BinOpKind::Shr, value, bit, size);
    let mut flags = push_low_bit_ref(stmts, out, size);
    let changed = push_binop_ref(stmts, BinOpKind::Xor, value, result, size);
    let of = push_shifted_bit_ref(stmts, changed, 63, size);
    let sf = push_shifted_bit_ref(stmts, result, 63, size);
    let zf = push_compare_ref(stmts, CondCode::Eq, result, zero, size);
    for (flag, position) in [(of, 11), (sf, 7), (zf, 6)] {
        let shift = push_constant_ref(stmts, position, size);
        let placed = push_binop_ref(stmts, BinOpKind::Shl, flag, shift, size);
        flags = push_binop_ref(stmts, BinOpKind::Or, flags, placed, size);
    }
    let pf = push_even_parity_low_byte_ref(stmts, result, size);
    let two = push_constant_ref(stmts, 2, size);
    let parity = push_binop_ref(stmts, BinOpKind::Shl, pf, two, size);
    flags = push_binop_ref(stmts, BinOpKind::Or, flags, parity, size);

    // Replace CF/PF/ZF/SF only for nonzero counts and OF only for one.
    let active = push_compare_ref(stmts, CondCode::Ne, count, zero, size);
    let status = push_constant_ref(stmts, 0xc5, size);
    let status_mask = push_binop_ref(stmts, BinOpKind::Mul, active, status, size);
    let single = push_compare_ref(stmts, CondCode::Eq, count, one, size);
    let eleven = push_constant_ref(stmts, 11, size);
    let of_mask = push_binop_ref(stmts, BinOpKind::Shl, single, eleven, size);
    let write = push_binop_ref(stmts, BinOpKind::Or, status_mask, of_mask, size);
    let old = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(old), Op::LoadRflags(LoadRflags)));
    let diff = push_binop_ref(stmts, BinOpKind::Xor, old, flags, size);
    let update = push_binop_ref(stmts, BinOpKind::And, diff, write, size);
    let value = push_binop_ref(stmts, BinOpKind::Xor, old, update, size);
    stmts.push(Stmt::new(None, Op::StoreRflags(StoreRflags { value })));
}

fn decode_group2(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = if matches!(opcode, 0xC0 | 0xD0 | 0xD2) {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    // RCL (/2) / RCR (/3): rotate-through-carry. Register-direct by-1 forms
    // use the compact persistent-CF expansion; every other register/memory
    // form uses the shared exact count expansion.
    if matches!(modrm.reg, 2 | 3) {
        let is_rcr = modrm.reg == 3;
        if matches!(opcode, 0xD0 | 0xD1) && modrm.mod_ == 3 {
            let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
            emit_rcl_rcr_by1(stmts, is_rcr, dst_reg, size);
            return Ok(1 + modrm_bytes);
        }
        if matches!(opcode, 0xC0 | 0xC1) && modrm.mod_ == 3 {
            let imm_offset = cursor + 1 + modrm_bytes;
            let imm = *bytes.get(imm_offset).ok_or(crate::DecodeError::Truncated)?;
            let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
            emit_rcl_rcr_imm(stmts, is_rcr, dst_reg, imm, size);
            return Ok(1 + modrm_bytes + 1);
        }
        if matches!(opcode, 0xD2 | 0xD3) && modrm.mod_ == 3 {
            let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
            emit_rcl_rcr_cl(stmts, is_rcr, dst_reg, size);
            return Ok(1 + modrm_bytes);
        }

        let (addr, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        debug_assert_eq!(used, modrm_bytes);
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadMem(LoadMem { addr, size })));
        let (raw_count, extra_bytes) = match opcode {
            0xC0 | 0xC1 => {
                let imm_offset = cursor + 1 + modrm_bytes;
                let imm = u64::from(*bytes.get(imm_offset).ok_or(crate::DecodeError::Truncated)?);
                let count = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(count),
                    Op::Constant(Constant {
                        value: imm,
                        size: OpSize::I8,
                    }),
                ));
                (count, 1)
            }
            0xD0 | 0xD1 => {
                let count = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(count),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I8,
                    }),
                ));
                (count, 0)
            }
            0xD2 | 0xD3 => {
                let count = alloc_ref(stmts);
                stmts.push(Stmt::new(
                    Some(count),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ));
                (count, 0)
            }
            _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
        };
        let (new_value, new_cf) = emit_rcl_rcr_value_count(stmts, is_rcr, value, raw_count, size);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: new_value,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreCarry(StoreCarry { value: new_cf }),
        ));
        return Ok(1 + modrm_bytes + extra_bytes);
    }
    let op = match modrm.reg {
        0 => BinOpKind::Rol,
        1 => BinOpKind::Ror,
        4 => BinOpKind::Shl,
        5 => BinOpKind::Shr,
        7 => BinOpKind::Sar,
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };
    let (shift, extra_bytes) = match opcode {
        0xC0 | 0xC1 => {
            let imm_offset = cursor + 1 + modrm_bytes;
            let imm = u64::from(*bytes.get(imm_offset).ok_or(crate::DecodeError::Truncated)?);
            let shift = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(shift),
                Op::Constant(Constant {
                    value: imm,
                    size: OpSize::I8,
                }),
            ));
            (shift, 1)
        }
        0xD0 | 0xD1 => {
            let shift = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(shift),
                Op::Constant(Constant {
                    value: 1,
                    size: OpSize::I8,
                }),
            ));
            (shift, 0)
        }
        0xD2 | 0xD3 => {
            let shift = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(shift),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rcx,
                    size: OpSize::I8,
                }),
            ));
            (shift, 0)
        }
        _ => return Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    };

    if modrm.mod_ == 3 {
        let reg = map_reg(modrm.rm, &prefixes.rex, false);
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadReg(LoadReg { reg, size })));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op,
                lhs: value,
                rhs: shift,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg,
                value: result,
                size,
            }),
        ));
        if opcode == 0xd3 && size == OpSize::I64 && op == BinOpKind::Shl {
            emit_shl64_cl_flags(stmts, value, shift, result);
        }
    } else {
        let (addr, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        debug_assert_eq!(used, modrm_bytes);
        let value = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(value), Op::LoadMem(LoadMem { addr, size })));
        let result = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(result),
            Op::BinOp(BinOp {
                op,
                lhs: value,
                rhs: shift,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: result,
                size,
            }),
        ));
    }

    Ok(1 + modrm_bytes + extra_bytes)
}

fn decode_compare_or_test(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    size: OpSize,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let reg = map_reg(modrm.reg, &prefixes.rex, true);
    let reg_operand = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(reg_operand),
        Op::LoadReg(LoadReg { reg, size }),
    ));

    let (rm_operand, used) = if modrm.mod_ == 3 {
        let rm_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: rm_reg, size }),
        ));
        (r, 1)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (r, used)
    };

    match bytes[cursor] {
        0x38 | 0x39 => {
            push_cmp_flags(stmts, rm_operand, reg_operand, size);
        }
        0x3a | 0x3b => {
            push_cmp_flags(stmts, reg_operand, rm_operand, size);
        }
        0x84 | 0x85 => push_alu_flags(stmts, BinOpKind::And, rm_operand, reg_operand, size),
        other => return Err(crate::DecodeError::UnsupportedOpcode(other)),
    }
    Ok(1 + used)
}

fn sign_extend_imm8_to_size(imm: u8, size: OpSize) -> u64 {
    match size {
        OpSize::I64 => i64::from(imm as i8).cast_unsigned(),
        OpSize::I32 => u64::from((i64::from(imm as i8) as i32).cast_unsigned()),
        OpSize::I16 => u64::from((i64::from(imm as i8) as i16).cast_unsigned()),
        OpSize::I8 => imm as u64,
    }
}

fn decode_imul_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm_bytes = if opcode == 0x6B {
        1
    } else if size == OpSize::I16 {
        2
    } else {
        4
    };
    let imm_offset = cursor + 1 + modrm_bytes;
    let mut imm = read_imm(bytes, imm_offset, imm_bytes)?;
    if opcode == 0x6B {
        imm = sign_extend_imm8_to_size(imm as u8, size);
    } else if size == OpSize::I64 {
        imm = i64::from(imm as i32).cast_unsigned();
    }

    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let lhs = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        r
    } else {
        let next = opcode_guest_pc.wrapping_add((1 + modrm_bytes + imm_bytes) as u64);
        let (addr_ref, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, next, stmts)?;
        debug_assert_eq!(used, modrm_bytes);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        r
    };

    let rhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rhs),
        Op::Constant(Constant { value: imm, size }),
    ));
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::BinOp(BinOp {
            op: BinOpKind::Mul,
            lhs,
            rhs,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    Ok(1 + modrm_bytes + imm_bytes)
}

fn decode_xchg(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = if opcode == 0x86 {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    };
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let reg_a = map_reg(modrm.reg, &prefixes.rex, true);

    let val_a = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(val_a),
        Op::LoadReg(LoadReg { reg: reg_a, size }),
    ));

    if modrm.mod_ == 3 {
        let reg_b = map_reg(modrm.rm, &prefixes.rex, false);
        let val_b = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(val_b),
            Op::LoadReg(LoadReg { reg: reg_b, size }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: reg_a,
                value: val_b,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: reg_b,
                value: val_a,
                size,
            }),
        ));
        Ok(2)
    } else {
        let len = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + len as u64);
        let (addr, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        let val_mem = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(val_mem),
            Op::AtomicXchg(AtomicXchg {
                addr,
                value: val_a,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: reg_a,
                value: val_mem,
                size,
            }),
        ));
        Ok(1 + used)
    }
}

fn decode_xchg_acc(prefixes: &PrefixSet, opcode: u8, stmts: &mut Vec<Stmt>) -> usize {
    let size = operand_size(prefixes, true);
    let other = map_reg_raw(opcode - 0x90, &prefixes.rex);
    let acc_val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(acc_val),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size,
        }),
    ));
    let other_val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(other_val),
        Op::LoadReg(LoadReg { reg: other, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: other_val,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: other,
            value: acc_val,
            size,
        }),
    ));
    1
}

fn decode_xlat(prefixes: &PrefixSet, stmts: &mut Vec<Stmt>) -> Result<usize, crate::DecodeError> {
    if prefixes.addr_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(0xD7));
    }

    let al = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(al),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size: OpSize::I8,
        }),
    ));
    let index = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(index),
        Op::Extend(Extend {
            value: al,
            from_size: OpSize::I8,
            to_size: OpSize::I64,
            is_signed: false,
        }),
    ));
    let base = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(base),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rbx,
            size: OpSize::I64,
        }),
    ));
    let addr = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(addr),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: base,
            rhs: index,
            size: OpSize::I64,
        }),
    ));
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadMem(LoadMem {
            addr,
            size: OpSize::I8,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value,
            size: OpSize::I8,
        }),
    ));
    Ok(1)
}

fn decode_x87_d9(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 && modrm.reg == 2 && modrm.rm == 0 {
        Ok(2)
    } else {
        Err(crate::DecodeError::UnsupportedOpcode(opcode))
    }
}

fn decode_x87_db(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
        || prefixes.operand_override
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 && modrm.reg == 4 && matches!(modrm.rm, 2 | 3) {
        Ok(2)
    } else {
        Err(crate::DecodeError::UnsupportedOpcode(opcode))
    }
}

fn string_op_size(prefixes: &PrefixSet, opcode: u8) -> OpSize {
    if matches!(opcode, 0xA4 | 0xA6 | 0xAA | 0xAC | 0xAE) {
        OpSize::I8
    } else {
        operand_size(prefixes, true)
    }
}

fn string_step(size: OpSize) -> u64 {
    match size {
        OpSize::I8 => 1,
        OpSize::I16 => 2,
        OpSize::I32 => 4,
        OpSize::I64 => 8,
    }
}

fn decode_lods(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.addr_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = string_op_size(prefixes, opcode);
    let rsi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsi,
            size: OpSize::I64,
        }),
    ));
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadMem(LoadMem { addr: rsi, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value,
            size,
        }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant {
            value: string_step(size),
            size: OpSize::I64,
        }),
    ));
    let next = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rsi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rsi,
            value: next,
            size: OpSize::I64,
        }),
    ));
    Ok(1)
}

fn decode_stos(
    prefixes: &PrefixSet,
    opcode: u8,
    instruction_guest_pc: u64,
    instruction_bytes: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.addr_override || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = string_op_size(prefixes, opcode);
    if let Some(rep) = prefixes.rep {
        if rep != 0xF3
            || (opcode == 0xAA && (prefixes.rex.present || prefixes.operand_override))
            || (opcode == 0xAB && prefixes.rex.w && prefixes.operand_override)
        {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        stmts.push(Stmt::new(
            None,
            Op::RepStos(RepStos {
                size,
                reverse: false,
                pc_of_rep: instruction_guest_pc,
                pc_after_rep: instruction_guest_pc.wrapping_add(instruction_bytes as u64),
            }),
        ));
        return Ok(1);
    }

    let rdi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rdi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rdi,
            size: OpSize::I64,
        }),
    ));
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreMem(StoreMem {
            addr: rdi,
            value,
            size,
        }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant {
            value: string_step(size),
            size: OpSize::I64,
        }),
    ));
    let next = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rdi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdi,
            value: next,
            size: OpSize::I64,
        }),
    ));
    Ok(1)
}

fn decode_scas(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.addr_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = string_op_size(prefixes, opcode);
    let rdi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rdi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rdi,
            size: OpSize::I64,
        }),
    ));
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size,
        }),
    ));
    let rhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rhs),
        Op::LoadMem(LoadMem { addr: rdi, size }),
    ));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags { lhs, rhs, size }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant {
            value: string_step(size),
            size: OpSize::I64,
        }),
    ));
    let next = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rdi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdi,
            value: next,
            size: OpSize::I64,
        }),
    ));
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::InvertArmCarry, None, None);
    Ok(1)
}

fn decode_cmps(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.addr_override
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.rep.is_some()
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = string_op_size(prefixes, opcode);
    let rsi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsi,
            size: OpSize::I64,
        }),
    ));
    let rdi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rdi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rdi,
            size: OpSize::I64,
        }),
    ));
    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadMem(LoadMem { addr: rsi, size }),
    ));
    let rhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rhs),
        Op::LoadMem(LoadMem { addr: rdi, size }),
    ));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags { lhs, rhs, size }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant {
            value: string_step(size),
            size: OpSize::I64,
        }),
    ));
    let next_rsi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next_rsi),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rsi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rsi,
            value: next_rsi,
            size: OpSize::I64,
        }),
    ));
    let next_rdi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next_rdi),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rdi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdi,
            value: next_rdi,
            size: OpSize::I64,
        }),
    ));
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::InvertArmCarry, None, None);
    Ok(1)
}

fn decode_movs(
    prefixes: &PrefixSet,
    opcode: u8,
    instruction_guest_pc: u64,
    instruction_bytes: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.addr_override || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = string_op_size(prefixes, opcode);
    if let Some(rep) = prefixes.rep {
        if rep != 0xF3
            || (opcode == 0xA4 && (prefixes.rex.present || prefixes.operand_override))
            || (opcode == 0xA5 && prefixes.rex.w && prefixes.operand_override)
        {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
        stmts.push(Stmt::new(
            None,
            Op::RepMovs(RepMovs {
                size,
                reverse: false,
                pc_of_rep: instruction_guest_pc,
                pc_after_rep: instruction_guest_pc.wrapping_add(instruction_bytes as u64),
            }),
        ));
        return Ok(1);
    }

    let rsi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsi,
            size: OpSize::I64,
        }),
    ));
    let rdi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rdi),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rdi,
            size: OpSize::I64,
        }),
    ));
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadMem(LoadMem { addr: rsi, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreMem(StoreMem {
            addr: rdi,
            value,
            size,
        }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant {
            value: string_step(size),
            size: OpSize::I64,
        }),
    ));
    let next_rsi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next_rsi),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rsi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rsi,
            value: next_rsi,
            size: OpSize::I64,
        }),
    ));
    let next_rdi = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(next_rdi),
        Op::BinOp(BinOp {
            op: BinOpKind::Add,
            lhs: rdi,
            rhs: one,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdi,
            value: next_rdi,
            size: OpSize::I64,
        }),
    ));
    Ok(1)
}

fn decode_sign_extend_acc(prefixes: &PrefixSet, stmts: &mut Vec<Stmt>) -> usize {
    let (from_size, to_size) = if prefixes.rex.w {
        (OpSize::I32, OpSize::I64)
    } else if prefixes.operand_override {
        (OpSize::I8, OpSize::I16)
    } else {
        (OpSize::I16, OpSize::I32)
    };
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size: from_size,
        }),
    ));
    let extended = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(extended),
        Op::Extend(Extend {
            value,
            from_size,
            to_size,
            is_signed: true,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rax,
            value: extended,
            size: to_size,
        }),
    ));
    1
}

fn decode_sign_extend_acc_to_dx(prefixes: &PrefixSet, stmts: &mut Vec<Stmt>) -> usize {
    let size = if prefixes.rex.w {
        OpSize::I64
    } else if prefixes.operand_override {
        OpSize::I16
    } else {
        OpSize::I32
    };
    let shift_bits = match size {
        OpSize::I64 => 63,
        OpSize::I32 => 31,
        OpSize::I16 => 15,
        OpSize::I8 => 7,
    };
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rax,
            size,
        }),
    ));
    let shift = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(shift),
        Op::Constant(Constant {
            value: shift_bits,
            size,
        }),
    ));
    let high = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(high),
        Op::BinOp(BinOp {
            op: BinOpKind::Sar,
            lhs: value,
            rhs: shift,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: Gpr::Rdx,
            value: high,
            size,
        }),
    ));
    1
}

fn decode_push_r(prefixes: &PrefixSet, opcode: u8, stmts: &mut Vec<Stmt>) -> usize {
    let reg_idx = opcode - 0x50;
    let reg = map_reg_raw(reg_idx, &prefixes.rex);
    let val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(val),
        Op::LoadReg(LoadReg {
            reg,
            size: OpSize::I64,
        }),
    ));
    // RSP adjustment via RspAdjust
    stmts.push(Stmt::new(
        None,
        Op::RspAdjust(RspAdjust { delta_bytes: -8 }),
    ));
    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreMem(StoreMem {
            addr: rsp,
            value: val,
            size: OpSize::I64,
        }),
    ));
    1
}

fn decode_push_imm(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rex.present || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (imm, consumed) = if opcode == 0x6A {
        let imm = i64::from(*bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)? as i8)
            .cast_unsigned();
        (imm, 2)
    } else {
        let imm_bytes = if prefixes.operand_override { 2 } else { 4 };
        let mut imm = read_imm(bytes, cursor + 1, imm_bytes)?;
        if imm_bytes == 4 {
            imm = i64::from(imm as i32).cast_unsigned();
        }
        (imm, 1 + imm_bytes)
    };

    let val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(val),
        Op::Constant(Constant {
            value: imm,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::RspAdjust(RspAdjust { delta_bytes: -8 }),
    ));
    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreMem(StoreMem {
            addr: rsp,
            value: val,
            size: OpSize::I64,
        }),
    ));
    Ok(consumed)
}

fn decode_pop_r(prefixes: &PrefixSet, opcode: u8, stmts: &mut Vec<Stmt>) -> usize {
    let reg_idx = opcode - 0x58;
    let reg = map_reg_raw(reg_idx, &prefixes.rex);
    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    let val = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(val),
        Op::LoadMem(LoadMem {
            addr: rsp,
            size: OpSize::I64,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg,
            value: val,
            size: OpSize::I64,
        }),
    ));
    // POP RSP replaces the incremented pointer with the loaded value.
    if reg != Gpr::Rsp {
        stmts.push(Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: 8 })));
    }
    1
}

fn decode_pop_rm(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.reg != 0 {
        return Err(crate::DecodeError::UnsupportedOpcode(0x8F));
    }

    let rsp = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(rsp),
        Op::LoadReg(LoadReg {
            reg: Gpr::Rsp,
            size: OpSize::I64,
        }),
    ));
    let value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(value),
        Op::LoadMem(LoadMem {
            addr: rsp,
            size: OpSize::I64,
        }),
    ));

    if modrm.mod_ == 3 {
        let dst_reg = map_reg(modrm.rm, &prefixes.rex, false);
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: dst_reg,
                value,
                size: OpSize::I64,
            }),
        ));
        // POP RSP replaces the incremented pointer with the loaded value.
        if dst_reg != Gpr::Rsp {
            stmts.push(Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: 8 })));
        }
        Ok(2)
    } else {
        let (addr, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value,
                size: OpSize::I64,
            }),
        ));
        stmts.push(Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: 8 })));
        Ok(1 + used)
    }
}

fn decode_movzx(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    from: OpSize,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg {
                reg: src_reg,
                size: from,
            }),
        ));
        (r, 1)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size: from,
            }),
        ));
        (r, used)
    };

    let extended = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(extended),
        Op::Extend(Extend {
            value: src,
            from_size: from,
            to_size: size,
            is_signed: false,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: extended,
            size,
        }),
    ));
    Ok(1 + used)
}

fn decode_movsx(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
    from: OpSize,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg {
                reg: src_reg,
                size: from,
            }),
        ));
        (r, 1)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size: from,
            }),
        ));
        (r, used)
    };

    let extended = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(extended),
        Op::Extend(Extend {
            value: src,
            from_size: from,
            to_size: size,
            is_signed: true,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: extended,
            size,
        }),
    ));
    Ok(1 + used)
}

fn decode_movsxd(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.operand_override {
        if prefixes.rep.is_some()
            || prefixes.lock
            || prefixes.segment.is_some()
            || prefixes.addr_override
            || prefixes.rex.present
        {
            return Err(crate::DecodeError::UnsupportedOpcode(0x63));
        }
        let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
        let modrm_bytes = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        stmts.push(Stmt::new(
            None,
            Op::Trap(Trap {
                kind: TrapKind::Sigill,
            }),
        ));
        return Ok(1 + modrm_bytes);
    }

    if prefixes.rep.is_some() || prefixes.lock || prefixes.addr_override {
        return Err(crate::DecodeError::UnsupportedOpcode(0x63));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if let Some(seg) = prefixes.segment {
        if modrm.mod_ == 3 || !matches!(seg, SegmentReg::Fs | SegmentReg::Gs) {
            return Err(crate::DecodeError::UnsupportedOpcode(0x63));
        }
    }
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg {
                reg: src_reg,
                size: OpSize::I32,
            }),
        ));
        (r, 1)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(1 + used as u64);
        let (addr_ref, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size: OpSize::I32,
            }),
        ));
        (r, used)
    };

    if prefixes.rex.w {
        let extended = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(extended),
            Op::Extend(Extend {
                value: src,
                from_size: OpSize::I32,
                to_size: OpSize::I64,
                is_signed: true,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: dst_reg,
                value: extended,
                size: OpSize::I64,
            }),
        ));
    } else {
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: dst_reg,
                value: src,
                size: OpSize::I32,
            }),
        ));
    }
    Ok(1 + used)
}

fn decode_cmov(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.lock {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }
    let (modrm, _) = modrm::parse_modrm(bytes, cursor + 1)?;
    if let Some(seg) = prefixes.segment {
        if !matches!(seg, SegmentReg::Fs | SegmentReg::Gs)
            || prefixes.addr_override
            || modrm.mod_ == 3
        {
            return Err(crate::DecodeError::UnsupportedOpcode(opcode));
        }
    }

    let condition = opcode & 0x0f;
    let cc = match condition {
        2 | 3 => push_carry_jcc_flags(stmts, condition == 2),
        10 | 11 if modrm.mod_ != 3 => push_parity_jcc_flags(stmts, condition == 10),
        _ => jcc_condition(opcode).ok_or(crate::DecodeError::UnsupportedOpcode(opcode))?,
    };
    let size = operand_size(prefixes, true);
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let false_value = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(false_value),
        Op::LoadReg(LoadReg { reg: dst_reg, size }),
    ));

    let (true_value, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (r, 1)
    } else {
        let length = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let (addr_ref, used) = emit_addr_with_size_at(
            modrm,
            prefixes,
            bytes,
            cursor + 1,
            opcode_guest_pc.wrapping_add(2 + length as u64),
            stmts,
        )?;
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (r, used)
    };

    let selected = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(selected),
        Op::Select(prisma_ir::Select {
            cc,
            true_value,
            false_value,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: selected,
            size,
        }),
    ));
    Ok(1 + used)
}

fn decode_setcc(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let condition = opcode & 0x0f;
    let cc = match condition {
        0x02 | 0x03 => push_carry_jcc_flags(stmts, condition == 0x02),
        0x0a | 0x0b if modrm.mod_ != 3 => push_parity_jcc_flags(stmts, condition == 0x0a),
        _ => jcc_condition(opcode).ok_or(crate::DecodeError::UnsupportedOpcode(opcode))?,
    };

    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant {
            value: 1,
            size: OpSize::I8,
        }),
    ));
    let zero = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zero),
        Op::Constant(Constant {
            value: 0,
            size: OpSize::I8,
        }),
    ));
    let selected = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(selected),
        Op::Select(prisma_ir::Select {
            cc,
            true_value: one,
            false_value: zero,
            size: OpSize::I8,
        }),
    ));

    if modrm.mod_ == 3 {
        let reg = map_reg(modrm.rm, &prefixes.rex, false);
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg,
                value: selected,
                size: OpSize::I8,
            }),
        ));
        Ok(2)
    } else {
        let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(2 + used as u64);
        let (addr, actual_used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        debug_assert_eq!(actual_used, used);
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: selected,
                size: OpSize::I8,
            }),
        ));
        Ok(1 + used)
    }
}

fn decode_popcnt(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (r, 1)
    } else {
        let (addr_ref, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (r, used)
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Popcnt(Popcnt { value: src, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::WriteFlagsPopcnt(prisma_ir::WriteFlagsPopcnt { src, size }),
    ));
    let clear = push_constant_ref(stmts, 0, OpSize::I64);
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::Clear, Some(clear), Some(clear));
    Ok(1 + used)
}

fn decode_lzcnt(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (r, 1)
    } else {
        let (addr_ref, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (r, used)
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Lzcnt(Lzcnt { value: src, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::WriteFlagsCountZero(prisma_ir::WriteFlagsCountZero { src, result, size }),
    ));
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::ArmCarry, None, None);
    Ok(1 + used)
}

fn decode_tzcnt(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (r, 1)
    } else {
        let (addr_ref, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size,
            }),
        ));
        (r, used)
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Tzcnt(Tzcnt { value: src, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::WriteFlagsCountZero(prisma_ir::WriteFlagsCountZero { src, result, size }),
    ));
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::ArmCarry, None, None);
    Ok(1 + used)
}

// BSF/BSR (bare 0F BC/BD). BSF = trailing-zero count; BSR = the high set-bit *index*
// = (bit_width - 1) - lzcnt (NOT lzcnt itself). x86 sets ZF=1 and leaves the
// destination unchanged when the source is zero, so a CmpFlags{src,0} sets ZF,
// a Select keeps the old destination on the zero case, and the same NZCV value
// is published to persistent RFLAGS for the next guest instruction.
fn decode_bsf_bsr(
    prefixes: &PrefixSet,
    _op2: u8,
    bytes: &[u8],
    cursor: usize,
    is_bsr: bool,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);

    let (src, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(src),
            Op::LoadReg(LoadReg { reg: src_reg, size }),
        ));
        (src, 1)
    } else {
        let (addr, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(src), Op::LoadMem(LoadMem { addr, size })));
        (src, used)
    };
    let old = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(old),
        Op::LoadReg(LoadReg { reg: dst_reg, size }),
    ));

    let count = if is_bsr {
        let lz = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(lz), Op::Lzcnt(Lzcnt { value: src, size })));
        let width = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(width),
            Op::Constant(Constant {
                value: u64::from(size.bit_width() - 1),
                size,
            }),
        ));
        let idx = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(idx),
            Op::BinOp(BinOp {
                op: BinOpKind::Sub,
                lhs: width,
                rhs: lz,
                size,
            }),
        ));
        idx
    } else {
        let tz = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(tz), Op::Tzcnt(Tzcnt { value: src, size })));
        tz
    };

    let zero = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zero),
        Op::Constant(Constant { value: 0, size }),
    ));
    // CmpFlags needs a result ref (the flags value); the Select then reads NZCV
    // by condition code. Sets ZF iff src == 0.
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags {
            lhs: src,
            rhs: zero,
            size,
        }),
    ));
    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Select(Select {
            cc: CondCode::Eq,
            true_value: old,
            false_value: count,
            size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size,
        }),
    ));
    // BSF/BSR define only ZF. Preserve the modelled CF/PF/AF values; SF/OF are
    // architecturally undefined and may follow the comparison. Publishing here
    // is essential because the next x86 instruction is translated separately
    // and otherwise reloads a stale ZF from the guest frame.
    push_store_rflags_from_nzcv(stmts, RflagsCarryMode::Preserve, None, None);
    Ok(1 + used)
}

// An assembler can fold high bit offsets into the displacement. The CPU
// masks the encoded immediate within the addressed operand.
fn decode_bt_group_imm8(
    prefixes: &PrefixSet,
    op2: u8,
    bytes: &[u8],
    cursor: usize,
    opcode_guest_pc: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if prefixes.lock || prefixes.rep.is_some() || modrm.reg < 4 {
        return Err(crate::DecodeError::UnsupportedOpcode(op2));
    }
    let size = operand_size(prefixes, true);
    let (src, reg, addr, used, imm) = if modrm.mod_ == 3 {
        let reg = map_reg(modrm.rm, &prefixes.rex, false);
        let used = 1;
        let imm = read_imm(bytes, cursor + 1 + used, 1)?;
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(src), Op::LoadReg(LoadReg { reg, size })));
        (src, Some(reg), None, used, imm)
    } else {
        let len = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
        let rip_after = opcode_guest_pc.wrapping_add(3 + len as u64);
        let (addr, used) =
            emit_addr_with_size_at(modrm, prefixes, bytes, cursor + 1, rip_after, stmts)?;
        let imm = read_imm(bytes, cursor + 1 + used, 1)?;
        let src = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(src), Op::LoadMem(LoadMem { addr, size })));
        (src, None, Some(addr), used, imm)
    };
    let bit_index = imm & u64::from(size.bit_width() - 1);

    let shift = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(shift),
        Op::Constant(Constant {
            value: bit_index,
            size,
        }),
    ));
    let one = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(one),
        Op::Constant(Constant { value: 1, size }),
    ));
    let mask = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(mask),
        Op::BinOp(BinOp {
            op: BinOpKind::Shl,
            lhs: one,
            rhs: shift,
            size,
        }),
    ));
    let oldbit = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(oldbit),
        Op::BinOp(BinOp {
            op: BinOpKind::And,
            lhs: src,
            rhs: mask,
            size,
        }),
    ));

    match modrm.reg {
        4 => {} // BT: test only, no store.
        5 => {
            // BTS: newval = src | mask.
            let newval = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(newval),
                Op::BinOp(BinOp {
                    op: BinOpKind::Or,
                    lhs: src,
                    rhs: mask,
                    size,
                }),
            ));
            store_bt_value(stmts, reg, addr, newval, size);
        }
        6 => {
            // BTR: newval = src & ~mask.
            let all_ones = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(all_ones),
                Op::Constant(Constant {
                    value: u64::MAX,
                    size,
                }),
            ));
            let inv_mask = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(inv_mask),
                Op::BinOp(BinOp {
                    op: BinOpKind::Xor,
                    lhs: mask,
                    rhs: all_ones,
                    size,
                }),
            ));
            let newval = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(newval),
                Op::BinOp(BinOp {
                    op: BinOpKind::And,
                    lhs: src,
                    rhs: inv_mask,
                    size,
                }),
            ));
            store_bt_value(stmts, reg, addr, newval, size);
        }
        7 => {
            // BTC: newval = src ^ mask.
            let newval = alloc_ref(stmts);
            stmts.push(Stmt::new(
                Some(newval),
                Op::BinOp(BinOp {
                    op: BinOpKind::Xor,
                    lhs: src,
                    rhs: mask,
                    size,
                }),
            ));
            store_bt_value(stmts, reg, addr, newval, size);
        }
        _ => return Err(crate::DecodeError::UnsupportedOpcode(op2)),
    }

    let zero = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(zero),
        Op::Constant(Constant { value: 0, size }),
    ));
    let bit = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(bit),
        Op::Compare(Compare {
            cc: CondCode::Ne,
            lhs: oldbit,
            rhs: zero,
            size,
        }),
    ));
    stmts.push(Stmt::new(None, Op::StoreCarry(StoreCarry { value: bit })));
    // CmpFlags(bit, 1) sets ARM C iff the old tested bit was set, matching the
    // existing carry-conditional lowering while RFLAGS publication is still
    // being completed.
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags {
            lhs: bit,
            rhs: one,
            size,
        }),
    ));
    // op2 + ModRM path + imm8 (consumed after the 0F escape byte).
    Ok(1 + used + 1)
}

fn decode_bt_rm_reg(
    prefixes: &PrefixSet,
    op2: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.lock || prefixes.rep.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(op2));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ != 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(op2));
    }

    let size = operand_size(prefixes, true);
    let source = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(source),
        Op::LoadReg(LoadReg {
            reg: map_reg(modrm.rm, &prefixes.rex, false),
            size,
        }),
    ));
    let raw_index = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(raw_index),
        Op::LoadReg(LoadReg {
            reg: map_reg(modrm.reg, &prefixes.rex, true),
            size,
        }),
    ));
    let reg = map_reg(modrm.rm, &prefixes.rex, false);
    emit_indexed_bit(stmts, op2, size, source, raw_index, Some(reg), None)?;
    Ok(2)
}

/// Memory bit strings for the system interpreter with exclusive guest RAM.
/// The returned IR must execute as one indivisible step, never as a shared-memory JIT block.
pub fn system_bit_memory64(bytes: &[u8], pc: u64) -> Result<Decoded, crate::DecodeError> {
    let (mut prefixes, pos) = crate::prefixes::parse_prefixes(bytes, 0);
    let &[0x0f, op @ (0xa3 | 0xab | 0xb3 | 0xbb | 0xba), ..] =
        bytes.get(pos..).ok_or(crate::DecodeError::Truncated)?
    else {
        return Err(if bytes.len() < pos + 2 {
            crate::DecodeError::Truncated
        } else {
            crate::DecodeError::UnsupportedOpcode(bytes[pos])
        });
    };
    let mr = pos + 2;
    let (modrm, _) = modrm::parse_modrm(bytes, mr)?;
    if prefixes.rep.is_some()
        || prefixes.segment.is_some()
        || prefixes.addr_override
        || prefixes.vex.is_some()
        || modrm.mod_ == 3
        || (op == 0xba && modrm.reg < 4)
    {
        return Err(crate::DecodeError::UnsupportedOpcode(op));
    }
    if prefixes.lock && (op == 0xa3 || (op == 0xba && modrm.reg == 4)) {
        return Err(crate::DecodeError::InvalidLock);
    }

    // LOCK is enforced by the exclusive owner of guest memory.
    prefixes.lock = false;
    let mut stmts = Vec::new();
    let bytes_consumed = if op == 0xba {
        pos + 1
            + decode_bt_group_imm8(
                &prefixes,
                op,
                bytes,
                pos + 1,
                pc.wrapping_add(pos as u64),
                &mut stmts,
            )?
    } else {
        let used = bytes_for_modrm(&modrm, bytes, mr)?;
        let next = pc.wrapping_add((mr + used) as u64);
        let (base, actual) = emit_addr_with_size_at(modrm, &prefixes, bytes, mr, next, &mut stmts)?;
        debug_assert_eq!(used, actual);
        let size = operand_size(&prefixes, true);
        let raw = alloc_ref(&mut stmts);
        stmts.push(Stmt::new(
            Some(raw),
            Op::LoadReg(LoadReg {
                reg: map_reg(modrm.reg, &prefixes.rex, true),
                size,
            }),
        ));
        // Signed bit offsets select an entire word (floor division), then a bit within it.
        let index = emit_extend_to_i64(&mut stmts, raw, size, true);
        let three = push_constant_ref(&mut stmts, 3, OpSize::I64);
        let bytes = push_binop_ref(&mut stmts, BinOpKind::Sar, index, three, OpSize::I64);
        let align = push_constant_ref(
            &mut stmts,
            !(u64::from(size.bit_width()) / 8 - 1),
            OpSize::I64,
        );
        let offset = push_binop_ref(&mut stmts, BinOpKind::And, bytes, align, OpSize::I64);
        let addr = push_binop_ref(&mut stmts, BinOpKind::Add, base, offset, OpSize::I64);
        let source = alloc_ref(&mut stmts);
        stmts.push(Stmt::new(Some(source), Op::LoadMem(LoadMem { addr, size })));
        emit_indexed_bit(&mut stmts, op, size, source, raw, None, Some(addr))?;
        mr + used
    };
    Ok(Decoded {
        stmts,
        bytes_consumed,
    })
}

fn emit_indexed_bit(
    stmts: &mut Vec<Stmt>,
    op2: u8,
    size: OpSize,
    source: Ref,
    raw_index: Ref,
    reg: Option<Gpr>,
    addr: Option<Ref>,
) -> Result<(), crate::DecodeError> {
    let index_mask = push_constant_ref(stmts, u64::from(size.bit_width() - 1), size);
    let bit_index = push_binop_ref(stmts, BinOpKind::And, raw_index, index_mask, size);
    let shifted = push_binop_ref(stmts, BinOpKind::Shr, source, bit_index, size);
    let one = push_constant_ref(stmts, 1, size);
    let bit = push_binop_ref(stmts, BinOpKind::And, shifted, one, size);

    if op2 != 0xA3 {
        let bit_mask = push_binop_ref(stmts, BinOpKind::Shl, one, bit_index, size);
        let value = match op2 {
            0xAB => push_binop_ref(stmts, BinOpKind::Or, source, bit_mask, size),
            0xB3 => {
                let all_ones = push_constant_ref(stmts, u64::MAX, size);
                let inverse = push_binop_ref(stmts, BinOpKind::Xor, bit_mask, all_ones, size);
                push_binop_ref(stmts, BinOpKind::And, source, inverse, size)
            }
            0xBB => push_binop_ref(stmts, BinOpKind::Xor, source, bit_mask, size),
            _ => return Err(crate::DecodeError::UnsupportedOpcode(op2)),
        };
        store_bt_value(stmts, reg, addr, value, size);
    }

    stmts.push(Stmt::new(None, Op::StoreCarry(StoreCarry { value: bit })));
    let flags = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(flags),
        Op::CmpFlags(CmpFlags {
            lhs: bit,
            rhs: one,
            size,
        }),
    ));
    Ok(())
}

fn store_bt_value(
    stmts: &mut Vec<Stmt>,
    reg: Option<Gpr>,
    addr: Option<Ref>,
    value: Ref,
    size: OpSize,
) {
    if let Some(reg) = reg {
        stmts.push(Stmt::new(None, Op::StoreReg(StoreReg { reg, value, size })));
    } else {
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr: addr.expect("memory BT/BTS/BTR/BTC has an address"),
                value,
                size,
            }),
        ));
    }
}

fn decode_bswap(
    prefixes: &PrefixSet,
    opcode: u8,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = operand_size(prefixes, true);
    if size == OpSize::I16 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let reg = map_reg(opcode & 0x07, &prefixes.rex, false);
    let src = alloc_ref(stmts);
    stmts.push(Stmt::new(Some(src), Op::LoadReg(LoadReg { reg, size })));

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Bswap(prisma_ir::Bswap { value: src, size }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg,
            value: result,
            size,
        }),
    ));
    Ok(1)
}

fn decode_three_byte_0f38(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let opcode = *bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
    match opcode {
        0xF0 | 0xF1 if prefixes.rep == Some(0xF2) => {
            decode_crc32c(prefixes, opcode, bytes, cursor + 1, stmts)
        }
        0xF0 | 0xF1 => decode_movbe(prefixes, opcode, bytes, cursor + 1, stmts),
        _ => Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    }
}

fn decode_three_byte_0f3a(
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    let opcode = *bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
    match opcode {
        0x44 => decode_pclmulqdq(prefixes, opcode, bytes, cursor + 1, stmts),
        0x60..=0x63 => decode_pcmpxstr(prefixes, opcode, bytes, cursor + 1, stmts),
        _ => Err(crate::DecodeError::UnsupportedOpcode(opcode)),
    }
}

fn map_xmm_index(idx: u8, rex: &RexPrefix, is_reg_field: bool) -> u8 {
    let ext = if is_reg_field { rex.r } else { rex.b };
    (idx & 0x7) | if ext { 0x8 } else { 0 }
}

fn decode_pclmulqdq(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !prefixes.operand_override
        || prefixes.rep.is_some()
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm8 = read_imm(bytes, cursor + 1 + used, 1)? as u8;
    let dst_xmm = map_xmm_index(modrm.reg, &prefixes.rex, true);

    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg { xmm_index: dst_xmm }),
    ));

    let rhs = if modrm.mod_ == 3 {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        r
    } else {
        let (addr, addr_used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        debug_assert_eq!(addr_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(r), Op::LoadVec(LoadVec { addr })));
        r
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::VecClMul(VecClMul {
            lhs,
            rhs,
            lhs_high: (imm8 & 0x01) != 0,
            rhs_high: (imm8 & 0x10) != 0,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreVecReg(StoreVecReg {
            xmm_index: dst_xmm,
            value: result,
        }),
    ));

    Ok(2 + used + 1)
}

fn decode_pcmpxstr(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if !prefixes.operand_override
        || prefixes.rep.is_some()
        || prefixes.lock
        || prefixes.segment.is_some()
        || prefixes.addr_override
    {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let used = bytes_for_modrm(&modrm, bytes, cursor + 1)?;
    let imm8 = read_imm(bytes, cursor + 1 + used, 1)? as u8;

    let lhs = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(lhs),
        Op::LoadVecReg(LoadVecReg {
            xmm_index: map_xmm_index(modrm.reg, &prefixes.rex, true),
        }),
    ));

    let rhs = if modrm.mod_ == 3 {
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadVecReg(LoadVecReg {
                xmm_index: map_xmm_index(modrm.rm, &prefixes.rex, false),
            }),
        ));
        r
    } else {
        let (addr, addr_used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        debug_assert_eq!(addr_used, used);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(r), Op::LoadVec(LoadVec { addr })));
        r
    };

    let explicit_lengths = opcode == 0x60 || opcode == 0x61;
    let (lhs_len, rhs_len) = if explicit_lengths {
        let lhs_len = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(lhs_len),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rax,
                size: OpSize::I32,
            }),
        ));
        let rhs_len = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(rhs_len),
            Op::LoadReg(LoadReg {
                reg: Gpr::Rdx,
                size: OpSize::I32,
            }),
        ));
        (Some(lhs_len), Some(rhs_len))
    } else {
        (None, None)
    };

    let result = alloc_ref(stmts);
    if opcode == 0x60 || opcode == 0x62 {
        stmts.push(Stmt::new(
            Some(result),
            Op::PcmpStrMask(PcmpStrMask {
                lhs,
                rhs,
                lhs_len,
                rhs_len,
                imm8,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreVecReg(StoreVecReg {
                xmm_index: 0,
                value: result,
            }),
        ));
    } else {
        stmts.push(Stmt::new(
            Some(result),
            Op::PcmpStrIndex(PcmpStrIndex {
                lhs,
                rhs,
                lhs_len,
                rhs_len,
                imm8,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rcx,
                value: result,
                size: OpSize::I32,
            }),
        ));
    }

    emit_pcmpxstr_flags(stmts, lhs, rhs, lhs_len, rhs_len, imm8);
    Ok(2 + used + 1)
}

fn emit_pcmpxstr_flags(
    stmts: &mut Vec<Stmt>,
    lhs: Ref,
    rhs: Ref,
    lhs_len: Option<Ref>,
    rhs_len: Option<Ref>,
    imm8: u8,
) {
    let packed = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(packed),
        Op::PcmpStrFlags(PcmpStrFlags {
            lhs,
            rhs,
            lhs_len,
            rhs_len,
            imm8,
        }),
    ));
    let cf = push_shifted_bit_ref(stmts, packed, 0, OpSize::I64);
    let zf = push_shifted_bit_ref(stmts, packed, 1, OpSize::I64);
    let sf = push_shifted_bit_ref(stmts, packed, 2, OpSize::I64);
    let of = push_shifted_bit_ref(stmts, packed, 3, OpSize::I64);
    let zero = push_constant_ref(stmts, 0, OpSize::I64);
    stmts.push(Stmt::new(None, Op::StoreCarry(StoreCarry { value: cf })));
    stmts.push(Stmt::new(
        None,
        Op::StoreRflagsFromBits(StoreRflagsFromBits {
            pf: Some(zero),
            af: Some(zero),
            zf,
            sf,
            of,
        }),
    ));
}

fn decode_movbe(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep.is_some() || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let size = operand_size(prefixes, true);
    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    if modrm.mod_ == 3 {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let reg = map_reg(modrm.reg, &prefixes.rex, true);
    let (addr, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;

    if opcode == 0xF0 {
        let loaded = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(loaded), Op::LoadMem(LoadMem { addr, size })));
        let swapped = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(swapped),
            Op::Bswap(prisma_ir::Bswap {
                value: loaded,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreReg(StoreReg {
                reg,
                value: swapped,
                size,
            }),
        ));
    } else {
        let loaded = alloc_ref(stmts);
        stmts.push(Stmt::new(Some(loaded), Op::LoadReg(LoadReg { reg, size })));
        let swapped = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(swapped),
            Op::Bswap(prisma_ir::Bswap {
                value: loaded,
                size,
            }),
        ));
        stmts.push(Stmt::new(
            None,
            Op::StoreMem(StoreMem {
                addr,
                value: swapped,
                size,
            }),
        ));
    }

    Ok(2 + used)
}

fn decode_crc32c(
    prefixes: &PrefixSet,
    opcode: u8,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<usize, crate::DecodeError> {
    if prefixes.rep != Some(0xF2) || prefixes.lock || prefixes.segment.is_some() {
        return Err(crate::DecodeError::UnsupportedOpcode(opcode));
    }

    let (modrm, _after) = modrm::parse_modrm(bytes, cursor + 1)?;
    let mut dst_size = OpSize::I32;
    let src_size = if opcode == 0xF0 {
        OpSize::I8
    } else if prefixes.operand_override {
        OpSize::I16
    } else if prefixes.rex.w {
        dst_size = OpSize::I64;
        OpSize::I64
    } else {
        OpSize::I32
    };

    let dst_reg = map_reg(modrm.reg, &prefixes.rex, true);
    let crc = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(crc),
        Op::LoadReg(LoadReg {
            reg: dst_reg,
            size: dst_size,
        }),
    ));

    let (data, used) = if modrm.mod_ == 3 {
        let src_reg = map_reg(modrm.rm, &prefixes.rex, false);
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadReg(LoadReg {
                reg: src_reg,
                size: src_size,
            }),
        ));
        (r, 1)
    } else {
        let (addr_ref, used) = emit_addr_with_size(modrm, prefixes, bytes, cursor + 1, stmts)?;
        let r = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(r),
            Op::LoadMem(LoadMem {
                addr: addr_ref,
                size: src_size,
            }),
        ));
        (r, used)
    };

    let result = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(result),
        Op::Crc32c(prisma_ir::Crc32c {
            crc,
            data,
            data_size: src_size,
        }),
    ));
    stmts.push(Stmt::new(
        None,
        Op::StoreReg(StoreReg {
            reg: dst_reg,
            value: result,
            size: dst_size,
        }),
    ));
    Ok(2 + used)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Register map from a 3-bit register index + REX extension.
fn map_reg_raw(idx: u8, rex: &RexPrefix) -> Gpr {
    let idx = idx & 0x7;
    match idx {
        0 => {
            if rex.b {
                Gpr::R8
            } else {
                Gpr::Rax
            }
        }
        1 => {
            if rex.b {
                Gpr::R9
            } else {
                Gpr::Rcx
            }
        }
        2 => {
            if rex.b {
                Gpr::R10
            } else {
                Gpr::Rdx
            }
        }
        3 => {
            if rex.b {
                Gpr::R11
            } else {
                Gpr::Rbx
            }
        }
        4 => {
            if rex.b {
                Gpr::R12
            } else {
                Gpr::Rsp
            }
        }
        5 => {
            if rex.b {
                Gpr::R13
            } else {
                Gpr::Rbp
            }
        }
        6 => {
            if rex.b {
                Gpr::R14
            } else {
                Gpr::Rsi
            }
        }
        7 => {
            if rex.b {
                Gpr::R15
            } else {
                Gpr::Rdi
            }
        }
        _ => unreachable!(),
    }
}

fn map_reg(idx: u8, rex: &RexPrefix, is_reg_field: bool) -> Gpr {
    let ext = if is_reg_field { rex.r } else { rex.b };
    let idx = idx & 0x7;
    match (idx, ext) {
        (0, false) => Gpr::Rax,
        (0, true) => Gpr::R8,
        (1, false) => Gpr::Rcx,
        (1, true) => Gpr::R9,
        (2, false) => Gpr::Rdx,
        (2, true) => Gpr::R10,
        (3, false) => Gpr::Rbx,
        (3, true) => Gpr::R11,
        (4, false) => Gpr::Rsp,
        (4, true) => Gpr::R12,
        (5, false) => Gpr::Rbp,
        (5, true) => Gpr::R13,
        (6, false) => Gpr::Rsi,
        (6, true) => Gpr::R14,
        (7, false) => Gpr::Rdi,
        (7, true) => Gpr::R15,
        _ => unreachable!(),
    }
}

fn bytes_for_modrm(
    modrm: &ModRm,
    bytes: &[u8],
    cursor: usize,
) -> Result<usize, crate::DecodeError> {
    let mut total = 1;
    if modrm.mod_ != 3 && modrm.rm == 4 {
        total += 1;
        let sib_byte = *bytes.get(cursor + 1).ok_or(crate::DecodeError::Truncated)?;
        let base = sib_byte & 0x7;
        match modrm.mod_ {
            0 if base == 5 => total += 4,
            1 => total += 1,
            2 => total += 4,
            _ => {}
        }
    } else if modrm.mod_ == 0 && modrm.rm == 5 {
        total += 4;
    } else {
        match modrm.mod_ {
            1 => total += 1,
            2 => total += 4,
            _ => {}
        }
    }
    if bytes.len().saturating_sub(cursor) < total {
        return Err(crate::DecodeError::Truncated);
    }
    Ok(total)
}

fn emit_addr_with_size(
    modrm: ModRm,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    stmts: &mut Vec<Stmt>,
) -> Result<(Ref, usize), crate::DecodeError> {
    emit_addr_with_size_at(modrm, prefixes, bytes, cursor, 0, stmts)
}

fn emit_addr_with_size_at(
    modrm: ModRm,
    prefixes: &PrefixSet,
    bytes: &[u8],
    cursor: usize,
    rip_after: u64,
    stmts: &mut Vec<Stmt>,
) -> Result<(Ref, usize), crate::DecodeError> {
    let n = bytes_for_modrm(&modrm, bytes, cursor)?;
    let sib = if modrm.mod_ != 3 && modrm.rm == 4 {
        Some(modrm::parse_sib(bytes, cursor + 1)?.0)
    } else {
        None
    };
    let disp_offset = cursor + 1 + usize::from(sib.is_some());
    let (addr, _next) = modrm::decode_addr(&modrm, sib.as_ref(), prefixes, bytes, disp_offset)?;
    let mut addr_ref = emit_addr_mode_at(&addr, rip_after, stmts);
    if let Some(seg) = prefixes.segment {
        let segment_base = alloc_ref(stmts);
        stmts.push(Stmt::new(
            Some(segment_base),
            Op::LoadSegBase(LoadSegBase { seg }),
        ));
        addr_ref = emit_addr_binop(stmts, BinOpKind::Add, segment_base, addr_ref);
    }
    Ok((addr_ref, n))
}

fn emit_addr_mode(addr: &modrm::AddrMode, stmts: &mut Vec<Stmt>) -> Ref {
    emit_addr_mode_at(addr, 0, stmts)
}

fn emit_addr_mode_at(addr: &modrm::AddrMode, rip_after: u64, stmts: &mut Vec<Stmt>) -> Ref {
    match addr {
        modrm::AddrMode::BaseDisp { base, disp } => {
            let base_ref = emit_load_addr_reg(stmts, *base);
            emit_add_disp(stmts, base_ref, *disp)
        }
        modrm::AddrMode::Indexed {
            base,
            index,
            scale,
            disp,
        } => {
            let index_ref = emit_load_addr_reg(stmts, *index);
            let scaled_index = if *scale == 1 {
                index_ref
            } else {
                let shift_ref = emit_addr_const(stmts, u64::from(scale.trailing_zeros()));
                emit_addr_binop(stmts, BinOpKind::Shl, index_ref, shift_ref)
            };
            let base_plus_index = base.map_or(scaled_index, |base| {
                let base_ref = emit_load_addr_reg(stmts, base);
                emit_addr_binop(stmts, BinOpKind::Add, base_ref, scaled_index)
            });
            emit_add_disp(stmts, base_plus_index, *disp)
        }
        modrm::AddrMode::RipRelative { disp } => {
            emit_addr_const(stmts, add_signed_disp(rip_after, *disp))
        }
        modrm::AddrMode::Absolute { disp } => emit_addr_const(stmts, add_signed_disp(0, *disp)),
        modrm::AddrMode::Register(reg) => emit_load_addr_reg(stmts, *reg),
    }
}

fn add_signed_disp(base: u64, disp: i64) -> u64 {
    if disp >= 0 {
        base.wrapping_add(disp.cast_unsigned())
    } else {
        base.wrapping_sub(disp.unsigned_abs())
    }
}

fn emit_load_addr_reg(stmts: &mut Vec<Stmt>, reg: Gpr) -> Ref {
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(r),
        Op::LoadReg(LoadReg {
            reg,
            size: OpSize::I64,
        }),
    ));
    r
}

fn emit_addr_const(stmts: &mut Vec<Stmt>, value: u64) -> Ref {
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(r),
        Op::Constant(Constant {
            value,
            size: OpSize::I64,
        }),
    ));
    r
}

fn emit_addr_binop(stmts: &mut Vec<Stmt>, op: BinOpKind, lhs: Ref, rhs: Ref) -> Ref {
    let r = alloc_ref(stmts);
    stmts.push(Stmt::new(
        Some(r),
        Op::BinOp(BinOp {
            op,
            lhs,
            rhs,
            size: OpSize::I64,
        }),
    ));
    r
}

fn emit_add_disp(stmts: &mut Vec<Stmt>, base_ref: Ref, disp: i64) -> Ref {
    if disp == 0 {
        return base_ref;
    }
    let disp_ref = emit_addr_const(stmts, disp.cast_unsigned());
    emit_addr_binop(stmts, BinOpKind::Add, base_ref, disp_ref)
}

fn alloc_ref(stmts: &mut Vec<Stmt>) -> Ref {
    let sequential =
        Ref::try_from(stmts.len()).expect("one decoded instruction cannot exhaust IR references");
    stmts
        .iter()
        .flat_map(Stmt::defined_refs)
        .try_fold(sequential, |next, defined| {
            defined.checked_add(1).map(|candidate| next.max(candidate))
        })
        .expect("one decoded instruction cannot exhaust IR references")
}

fn read_imm(bytes: &[u8], offset: usize, n: usize) -> Result<u64, crate::DecodeError> {
    let slice = bytes
        .get(offset..offset + n)
        .ok_or(crate::DecodeError::Truncated)?;
    let mut buf = [0u8; 8];
    for (i, &b) in slice.iter().enumerate() {
        buf[i] = b;
    }
    Ok(u64::from_le_bytes(buf))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    use prisma_ir::{
        AluFlags, AluFlagsPreserveCarry, BinOp, BinOpKind, Bswap, CallReg, CallRel, CondCode,
        CondJumpRel, Constant, Cpuid, Extend, Fence, FenceKind, Gpr, GprFromXmm, JumpReg, JumpRel,
        LoadMem, LoadReg, LoadSegBase, LoadVec, LoadVecReg, Op, OpSize, PcmpStrFlags, PcmpStrIndex,
        PcmpStrMask, Popcnt, Rdtsc, RetAdjusted, Return, RspAdjust, Select, Stmt, StoreMem,
        StoreReg, StoreRflagsFromBits, StoreVec, StoreVecReg, Syscall, Trap, TrapKind, VecF16Cvt,
        VecF16CvtKind, Xgetbv, XmmFromGpr,
    };

    fn without_rflags_publish(stmts: &[Stmt]) -> Vec<Stmt> {
        without_flag_publish_scaffolding(stmts, false)
    }

    fn without_flag_side_effects(stmts: &[Stmt]) -> Vec<Stmt> {
        without_flag_publish_scaffolding(stmts, true)
    }

    fn without_flag_publish_scaffolding(stmts: &[Stmt], remove_alu_flags: bool) -> Vec<Stmt> {
        let mut result_to_stmt = HashMap::<Ref, usize>::new();
        for (idx, stmt) in stmts.iter().enumerate() {
            if let Some(result) = stmt.result {
                result_to_stmt.insert(result, idx);
            }
        }

        let mut roots = Vec::<Ref>::new();
        for stmt in stmts {
            if let Op::StoreRflagsFromNzcv(store) = &stmt.op {
                roots.extend(store.pf);
                roots.extend(store.af);
            }
        }

        let mut potential_refs = HashSet::<Ref>::new();
        let mut potential_indices = HashSet::<usize>::new();
        let mut stack = roots.clone();
        while let Some(r) = stack.pop() {
            if !potential_refs.insert(r) {
                continue;
            }
            let Some(&idx) = result_to_stmt.get(&r) else {
                continue;
            };
            potential_indices.insert(idx);
            stack.extend(operand_refs(&stmts[idx]));
        }

        let mut external_refs = HashSet::<Ref>::new();
        for (idx, stmt) in stmts.iter().enumerate() {
            if potential_indices.contains(&idx)
                || is_removed_flag_side_effect(stmt, remove_alu_flags)
            {
                continue;
            }
            for r in operand_refs(stmt) {
                if potential_refs.contains(&r) {
                    external_refs.insert(r);
                }
            }
        }

        let mut removable = HashSet::<usize>::new();
        let mut stack = roots;
        while let Some(r) = stack.pop() {
            if external_refs.contains(&r) {
                continue;
            }
            let Some(&idx) = result_to_stmt.get(&r) else {
                continue;
            };
            if !removable.insert(idx) {
                continue;
            }
            stack.extend(operand_refs(&stmts[idx]));
        }

        loop {
            let mut changed = false;
            for (idx, stmt) in stmts.iter().enumerate() {
                if removable.contains(&idx) || is_removed_flag_side_effect(stmt, remove_alu_flags) {
                    continue;
                }
                for r in operand_refs(stmt) {
                    if let Some(producer) = result_to_stmt.get(&r) {
                        if removable.remove(producer) {
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let kept = stmts
            .iter()
            .enumerate()
            .filter(|(idx, stmt)| {
                !removable.contains(idx) && !is_removed_flag_side_effect(stmt, remove_alu_flags)
            })
            .map(|(_, stmt)| stmt.clone())
            .collect();
        normalize_refs(kept)
    }

    fn is_removed_flag_side_effect(stmt: &Stmt, remove_alu_flags: bool) -> bool {
        matches!(stmt.op, Op::StoreRflagsFromNzcv(_))
            || (remove_alu_flags
                && matches!(stmt.op, Op::AluFlags(_) | Op::AluFlagsPreserveCarry(_)))
    }

    fn operand_refs(stmt: &Stmt) -> Vec<Ref> {
        let mut refs = Vec::new();
        let mut op = stmt.op.clone();
        op.map_refs(|r| {
            refs.push(r);
            r
        });
        refs
    }

    fn normalize_refs(stmts: Vec<Stmt>) -> Vec<Stmt> {
        let mut refs = HashMap::<Ref, Ref>::new();
        for (idx, stmt) in stmts.iter().enumerate() {
            if let Some(old) = stmt.result {
                refs.insert(old, idx as Ref);
            }
        }
        let mut next_secondary = Ref::try_from(stmts.len()).expect("test IR fits in Ref");
        for stmt in &stmts {
            for defined in stmt.defined_refs() {
                if Some(defined) != stmt.result {
                    refs.insert(defined, next_secondary);
                    next_secondary += 1;
                }
            }
        }

        stmts
            .into_iter()
            .enumerate()
            .map(|(idx, mut stmt)| {
                let has_primary_result = stmt.result.is_some();
                stmt.map_refs(|r| refs.get(&r).copied().unwrap_or(r));
                if has_primary_result {
                    stmt.result = Some(idx as Ref);
                }
                stmt
            })
            .collect()
    }

    fn assert_rflags_publish(stmts: &[Stmt], carry: RflagsCarryMode) {
        assert!(
            stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv {
                    carry: actual, ..
                }) if actual == carry
            )),
            "missing StoreRflagsFromNzcv({carry:?}) in {stmts:?}"
        );
    }

    fn assert_rflags_bits_publish(stmts: &[Stmt]) {
        assert!(
            stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreRflagsFromBits(StoreRflagsFromBits {
                    pf: Some(_),
                    af: Some(_),
                    ..
                })
            )),
            "missing StoreRflagsFromBits with PF/AF in {stmts:?}"
        );
    }

    #[test]
    fn decode_nop() {
        let d = decode_one(b"\x90", 0).unwrap();
        assert_eq!(d.stmts.len(), 0);
        assert_eq!(d.bytes_consumed, 1);

        let pause = decode_one(b"\xF3\x90", 0).unwrap();
        assert_eq!(pause.bytes_consumed, 2);
        assert_eq!(pause.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\xF2\x90", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x90))
        );
    }

    #[test]
    fn decode_fwait_as_noop() {
        let d = decode_one(b"\x9B", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(d.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\xF3\x9B", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x9B))
        );
    }

    #[test]
    fn decode_cld_as_forward_string_noop() {
        let d = decode_one(b"\xFC", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(d.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\xF3\xFC", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xFC))
        );
    }

    #[test]
    fn decode_multibyte_nop_rm() {
        let d = decode_one(b"\x0F\x1F\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(d.stmts, [] as [prisma_ir::Stmt; 0]);

        let d = decode_one(b"\x0F\x1F\x44\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(d.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\x0F\x1F\xC8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x1F))
        );
    }

    #[test]
    fn decode_prefetch_consumes_memory_operand_as_noop() {
        let simple = decode_one(b"\x0F\x18\x08", 0).unwrap();
        assert_eq!(simple.bytes_consumed, 3);
        assert_eq!(simple.stmts, [] as [prisma_ir::Stmt; 0]);

        let sib_disp = decode_one(b"\x0F\x18\x94\x88\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(sib_disp.bytes_consumed, 8);
        assert_eq!(sib_disp.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\x0F\x18\x20", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x18))
        );
        assert_eq!(
            decode_one(b"\x0F\x18\xC0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x18))
        );
    }

    #[test]
    fn decode_xgetbv_writes_eax_edx_from_xcr_value() {
        let d = decode_one(b"\x0F\x01\xD0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::Xgetbv(Xgetbv)),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 32,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shr,
                        lhs: 0,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdx,
                        value: 3,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );

        assert_eq!(
            decode_one(b"\x0F\x01\xD2", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x01))
        );
        assert_eq!(
            decode_one(b"\x66\x0F\x01\xD0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x01))
        );
    }

    #[test]
    fn decode_syscall_emits_syscall_op() {
        let d = decode_one(b"\x0F\x05", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(d.stmts, vec![Stmt::new(None, Op::Syscall(Syscall))]);

        assert_eq!(
            decode_one(b"\xF3\x0F\x05", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x05))
        );
    }

    #[test]
    fn decode_ud2_emits_sigill_trap() {
        let d = decode_one(b"\x0F\x0B", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigill,
                }),
            )]
        );

        assert_eq!(
            decode_one(b"\xF3\x0F\x0B", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x0B))
        );
    }

    #[test]
    fn decode_invd_wbinvd_emit_sigill_traps() {
        for bytes in [
            b"\x0F\x08".as_slice(),
            b"\x0F\x09".as_slice(),
            b"\xF3\x0F\x09".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\xF3\x0F\x08", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x08))
        );
    }

    #[test]
    fn decode_int3_and_hlt_emit_traps() {
        let int3 = decode_one(b"\xCC", 0).unwrap();
        assert_eq!(int3.bytes_consumed, 1);
        assert_eq!(
            int3.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigtrap,
                }),
            )]
        );

        let hlt = decode_one(b"\xF4", 0).unwrap();
        assert_eq!(hlt.bytes_consumed, 1);
        assert_eq!(
            hlt.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigill,
                }),
            )]
        );

        assert_eq!(
            decode_one(b"\xF3\xCC", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xCC))
        );
    }

    #[test]
    fn decode_icebp_emits_sigtrap() {
        let d = decode_one(b"\xF1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigtrap,
                }),
            )]
        );

        assert_eq!(
            decode_one(b"\xF3\xF1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xF1))
        );
    }

    #[test]
    fn decode_cli_sti_emit_sigill_traps() {
        for bytes in [b"\xFA".as_slice(), b"\xFB".as_slice()] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 1);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\xF3\xFA", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xFA))
        );
    }

    #[test]
    fn decode_int_imm8_emits_sigtrap_and_consumes_vector() {
        let d = decode_one(b"\xCD\x80", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigtrap,
                }),
            )]
        );

        assert_eq!(decode_one(b"\xCD", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xF3\xCD\x80", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xCD))
        );
    }

    #[test]
    fn decode_legacy_long_mode_invalids_emit_sigill_traps() {
        for bytes in [
            b"\x06".as_slice(),
            b"\x07".as_slice(),
            b"\x0E".as_slice(),
            b"\x16".as_slice(),
            b"\x17".as_slice(),
            b"\x1E".as_slice(),
            b"\x1F".as_slice(),
            b"\x27".as_slice(),
            b"\x2F".as_slice(),
            b"\x37".as_slice(),
            b"\x3F".as_slice(),
            b"\x60".as_slice(),
            b"\x61".as_slice(),
            b"\x9A".as_slice(),
            b"\xCE".as_slice(),
            b"\xD6".as_slice(),
            b"\xEA".as_slice(),
            b"\xD4\x0A".as_slice(),
            b"\xD5\x0A".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(decode_one(b"\xD4", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\x66\x27", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x27))
        );
        assert_eq!(
            decode_one(b"\xF3\xD5\x0A", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xD5))
        );
    }

    #[test]
    fn decode_io_instructions_emit_sigill_traps() {
        for bytes in [
            b"\xE4\x20".as_slice(),
            b"\xE5\x20".as_slice(),
            b"\xE6\x20".as_slice(),
            b"\xE7\x20".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        for bytes in [
            b"\xEC".as_slice(),
            b"\xED".as_slice(),
            b"\xEE".as_slice(),
            b"\xEF".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 1);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(decode_one(b"\xE4", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xF3\xEC", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xEC))
        );
    }

    #[test]
    fn decode_cpuid_emits_cpuid_op() {
        let d = decode_one(b"\x0F\xA2", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(d.stmts, vec![Stmt::new(None, Op::Cpuid(Cpuid))]);

        assert_eq!(
            decode_one(b"\xF3\x0F\xA2", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xA2))
        );
    }

    #[test]
    fn decode_pclmulqdq_register_form() {
        let d = decode_one(b"\x66\x0F\x3A\x44\xC1\x11", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(Some(1), Op::LoadVecReg(LoadVecReg { xmm_index: 1 })),
                Stmt::new(
                    Some(2),
                    Op::VecClMul(VecClMul {
                        lhs: 0,
                        rhs: 1,
                        lhs_high: true,
                        rhs_high: true,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 2,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_pcmpistri_register_form() {
        let d = decode_one(b"\x66\x0F\x3A\x63\xC1\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            &d.stmts[..4],
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(Some(1), Op::LoadVecReg(LoadVecReg { xmm_index: 1 })),
                Stmt::new(
                    Some(2),
                    Op::PcmpStrIndex(PcmpStrIndex {
                        lhs: 0,
                        rhs: 1,
                        lhs_len: None,
                        rhs_len: None,
                        imm8: 0,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 2,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::PcmpStrFlags(PcmpStrFlags {
                lhs: 0,
                rhs: 1,
                lhs_len: None,
                rhs_len: None,
                imm8: 0,
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
        assert_rflags_bits_publish(&d.stmts);
    }

    #[test]
    fn decode_pcmpestrm_register_form_with_explicit_lengths() {
        let d = decode_one(b"\x66\x0F\x3A\x60\xC1\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            &d.stmts[..6],
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(Some(1), Op::LoadVecReg(LoadVecReg { xmm_index: 1 })),
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdx,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::PcmpStrMask(PcmpStrMask {
                        lhs: 0,
                        rhs: 1,
                        lhs_len: Some(2),
                        rhs_len: Some(3),
                        imm8: 8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 4,
                    }),
                ),
            ]
        );
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::PcmpStrFlags(PcmpStrFlags {
                lhs: 0,
                rhs: 1,
                lhs_len: Some(2),
                rhs_len: Some(3),
                imm8: 8,
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
        assert_rflags_bits_publish(&d.stmts);
    }

    #[test]
    fn decode_pcmpistrm_memory_form_honors_rex_xmm_index() {
        let d = decode_one(b"\x66\x44\x0F\x3A\x62\x48\x10\x40", 0).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                result: Some(0),
                op: Op::LoadVecReg(LoadVecReg { xmm_index: 9 })
            })
        ));

        let rhs = d
            .stmts
            .iter()
            .find_map(|stmt| match stmt {
                Stmt {
                    result: Some(r),
                    op: Op::LoadVec(LoadVec { .. }),
                } => Some(*r),
                _ => None,
            })
            .expect("memory PCMPISTRM must load a vector operand");
        let mut saw_pcmp = false;
        for stmt in &d.stmts {
            if let Stmt {
                result: Some(_),
                op:
                    Op::PcmpStrMask(PcmpStrMask {
                        lhs,
                        rhs: pcmp_rhs,
                        lhs_len,
                        rhs_len,
                        imm8,
                    }),
            } = stmt
            {
                assert_eq!(*lhs, 0);
                assert_eq!(*pcmp_rhs, rhs);
                assert_eq!(*lhs_len, None);
                assert_eq!(*rhs_len, None);
                assert_eq!(*imm8, 0x40);
                saw_pcmp = true;
            }
        }
        assert!(saw_pcmp, "memory PCMPISTRM must emit PcmpStrMask");
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt,
            Stmt {
                result: None,
                op: Op::StoreVecReg(StoreVecReg { xmm_index: 0, .. })
            }
        )));
        assert!(d.stmts.iter().any(|s| matches!(s.op, Op::PcmpStrFlags(_))));
        assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
        assert_rflags_bits_publish(&d.stmts);
    }

    #[test]
    fn decode_pcmpxstr_requires_exact_legacy_prefixes() {
        assert_eq!(
            decode_one(b"\x0F\x3A\x63\xC1\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x63))
        );
        assert_eq!(
            decode_one(b"\xF3\x66\x0F\x3A\x63\xC1\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x63))
        );
    }

    #[test]
    fn decode_prefetchw_consumes_memory_operand_as_noop() {
        let simple = decode_one(b"\x0F\x0D\x08", 0).unwrap();
        assert_eq!(simple.bytes_consumed, 3);
        assert_eq!(simple.stmts, [] as [prisma_ir::Stmt; 0]);

        let sib_disp = decode_one(b"\x0F\x0D\x84\x88\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(sib_disp.bytes_consumed, 8);
        assert_eq!(sib_disp.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\x0F\x0D\x10", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x0D))
        );
        assert_eq!(
            decode_one(b"\x0F\x0D\xC8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x0D))
        );
    }

    #[test]
    fn decode_emms_and_femms_as_noops() {
        let emms = decode_one(b"\x0F\x77", 0).unwrap();
        assert_eq!(emms.bytes_consumed, 2);
        assert_eq!(emms.stmts, [] as [prisma_ir::Stmt; 0]);

        let femms = decode_one(b"\x0F\x0E", 0).unwrap();
        assert_eq!(femms.bytes_consumed, 2);
        assert_eq!(femms.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\x66\x0F\x77", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x77))
        );
        assert_eq!(
            decode_one(b"\xF3\x0F\x0E", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x0E))
        );
    }

    #[test]
    fn decode_endbr_instructions_as_noops() {
        let endbr64 = decode_one(b"\xF3\x0F\x1E\xFA", 0).unwrap();
        assert_eq!(endbr64.bytes_consumed, 4);
        assert_eq!(endbr64.stmts, [] as [prisma_ir::Stmt; 0]);

        let endbr32 = decode_one(b"\xF3\x0F\x1E\xFB", 0).unwrap();
        assert_eq!(endbr32.bytes_consumed, 4);
        assert_eq!(endbr32.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\x0F\x1E\xFA", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x1E))
        );
        assert_eq!(
            decode_one(b"\xF3\x0F\x1E\xFC", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x1E))
        );
        assert_eq!(
            decode_one(b"\xF3\x0F\x1E", 0),
            Err(crate::DecodeError::Truncated)
        );
    }

    #[test]
    fn decode_fence_instructions_emit_fence_ops() {
        for (bytes, kind) in [
            (b"\x0F\xAE\xE8".as_slice(), FenceKind::Lfence),
            (b"\x0F\xAE\xF0".as_slice(), FenceKind::Mfence),
            (b"\x0F\xAE\xF8".as_slice(), FenceKind::Sfence),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert_eq!(d.stmts, vec![Stmt::new(None, Op::Fence(Fence { kind }))]);
        }

        for mr in 0xe8..=0xff {
            let d = decode_one(&[15, 0xae, mr], 0).unwrap();
            let kind = [FenceKind::Lfence, FenceKind::Mfence, FenceKind::Sfence]
                [usize::from((mr - 0xe8) >> 3)];
            assert_eq!(d.stmts, vec![Stmt::new(None, Op::Fence(Fence { kind }))]);
        }
        assert_eq!(
            decode_one(b"\x0F\xAE\x20", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xAE))
        );
    }

    #[test]
    fn decode_vcvtph2ps_register_and_memory_forms() {
        let reg = decode_one(b"\xC4\xE2\x79\x13\xC1", 0).unwrap();
        assert_eq!(reg.bytes_consumed, 5);
        assert_eq!(
            reg.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 1 })),
                Stmt::new(
                    Some(1),
                    Op::VecF16Cvt(VecF16Cvt {
                        kind: VecF16CvtKind::PhToPs,
                        src: 0,
                        rounding: 0,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 1,
                    }),
                ),
            ]
        );

        let mem = decode_one(b"\xC4\xE2\x79\x13\x00", 0).unwrap();
        assert_eq!(mem.bytes_consumed, 5);
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::XmmFromGpr(XmmFromGpr {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::VecF16Cvt(VecF16Cvt {
                kind: VecF16CvtKind::PhToPs,
                ..
            })
        )));
    }

    #[test]
    fn decode_vcvtps2ph_register_and_memory_forms() {
        let reg = decode_one(b"\xC4\xE3\x79\x1D\xC1\x00", 0).unwrap();
        assert_eq!(reg.bytes_consumed, 6);
        assert_eq!(
            reg.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(
                    Some(1),
                    Op::VecF16Cvt(VecF16Cvt {
                        kind: VecF16CvtKind::PsToPh,
                        src: 0,
                        rounding: 0,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 1,
                        value: 1,
                    }),
                ),
            ]
        );

        let mem = decode_one(b"\xC4\xE3\x79\x1D\x00\x00", 0).unwrap();
        assert_eq!(mem.bytes_consumed, 6);
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::VecF16Cvt(VecF16Cvt {
                kind: VecF16CvtKind::PsToPh,
                ..
            })
        )));
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::GprFromXmm(GprFromXmm {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreMem(StoreMem {
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn decode_f16c_rejects_non_reserved_vvvv_or_256_bit_forms() {
        // Wire vvvv = 1110 (decoded 1) — reserved field must be 1111.
        assert_eq!(
            decode_one(b"\xC4\xE2\x71\x13\xC1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x13))
        );
        // VEX.L = 1 — no 256-bit F16C forms in this slice.
        assert_eq!(
            decode_one(b"\xC4\xE2\x7D\x13\xC1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x13))
        );
        // VEX.W = 1 — F16C is W0-only.
        assert_eq!(
            decode_one(b"\xC4\xE3\xF9\x1D\xC1\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x1D))
        );
        assert_eq!(
            decode_one(b"\xC4\xE3\x71\x1D\xC1\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x1D))
        );
    }

    #[test]
    fn decode_vex_bmi1_andn_register_and_memory_forms() {
        for (name, prog, has_mem) in [
            ("andn_rax_rcx_rdx", &b"\xC4\xE2\xF0\xF2\xC2"[..], false),
            ("andn_rax_rcx_mrax", &b"\xC4\xE2\xF0\xF2\x00"[..], true),
        ] {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "{name}: bytes");
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rcx,
                    size: OpSize::I64
                })
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::BinOp(BinOp {
                    op: BinOpKind::Xor,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::BinOp(BinOp {
                    op: BinOpKind::And,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert_eq!(
                d.stmts.iter().any(|stmt| matches!(stmt.op, Op::LoadMem(_))),
                has_mem,
                "{name}: memory source"
            );
            assert!(d
                .stmts
                .iter()
                .any(|stmt| matches!(stmt.op, Op::StoreCarry(_))));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreRflagsFromBits(StoreRflagsFromBits {
                    pf: None,
                    af: None,
                    ..
                })
            )));
        }
    }

    #[test]
    fn decode_vex_bmi1_bls_group_register_forms() {
        for (name, prog, expected_op) in [
            ("blsr_rax_rdx", &b"\xC4\xE2\xF8\xF3\xCA"[..], BinOpKind::And),
            (
                "blsmsk_rax_rdx",
                &b"\xC4\xE2\xF8\xF3\xD2"[..],
                BinOpKind::Xor,
            ),
            ("blsi_rax_rdx", &b"\xC4\xE2\xF8\xF3\xDA"[..], BinOpKind::And),
        ] {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "{name}: bytes");
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rdx,
                    size: OpSize::I64
                })
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::BinOp(BinOp {
                    op,
                    size: OpSize::I64,
                    ..
                }) if op == expected_op
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d
                .stmts
                .iter()
                .any(|stmt| matches!(stmt.op, Op::StoreCarry(_))));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreRflagsFromBits(StoreRflagsFromBits {
                    pf: None,
                    af: None,
                    ..
                })
            )));
        }
    }

    #[test]
    fn decode_vex_bmi1_bextr_register_and_memory_forms() {
        for (name, prog, has_mem) in [
            ("bextr_rax_rdx_rcx", &b"\xC4\xE2\xF0\xF7\xC2"[..], false),
            ("bextr_rax_mrax_rcx", &b"\xC4\xE2\xF0\xF7\x00"[..], true),
        ] {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "{name}: bytes");
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rcx,
                    size: OpSize::I64
                })
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert_eq!(
                d.stmts.iter().any(|stmt| matches!(stmt.op, Op::LoadMem(_))),
                has_mem,
                "{name}: memory source"
            );
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::Select(Select {
                    cc: CondCode::Uge,
                    ..
                })
            )));
            assert!(d
                .stmts
                .iter()
                .any(|stmt| matches!(stmt.op, Op::LoadRflags(_))));
            assert!(d
                .stmts
                .iter()
                .any(|stmt| matches!(stmt.op, Op::StoreCarry(_))));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::StoreRflagsFromBits(StoreRflagsFromBits {
                    pf: None,
                    af: None,
                    ..
                })
            )));
        }
    }

    #[test]
    fn decode_vex_bmi1_rejects_deferred_or_invalid_forms() {
        assert_eq!(
            decode_one(b"\xC4\xE2\xF8\xFF\xC2", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xFF))
        );
        assert_eq!(
            decode_one(b"\xC4\xE2\xFC\xF3\xCA", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xF3))
        );
        assert_eq!(
            decode_one(b"\xC4\xE2\xF9\xF3\xCA", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xF3))
        );
    }

    #[test]
    fn decode_rdtsc_writes_eax_edx_from_counter() {
        let d = decode_one(b"\x0F\x31", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::Rdtsc(Rdtsc)),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 32,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shr,
                        lhs: 0,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdx,
                        value: 3,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );

        assert_eq!(
            decode_one(b"\xF3\x0F\x31", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x31))
        );
    }

    #[test]
    fn decode_clflush_consumes_memory_operand_as_noop() {
        let simple = decode_one(b"\x0F\xAE\x38", 0).unwrap();
        assert_eq!(simple.bytes_consumed, 3);
        assert_eq!(simple.stmts, [] as [prisma_ir::Stmt; 0]);

        let sib_disp = decode_one(b"\x0F\xAE\xBC\x88\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(sib_disp.bytes_consumed, 8);
        assert_eq!(sib_disp.stmts, [] as [prisma_ir::Stmt; 0]);

        let clwb = decode_one(b"\x66\x0F\xAE\x30", 0).unwrap();
        assert_eq!(clwb.bytes_consumed, 4);
        assert_eq!(clwb.stmts, [] as [prisma_ir::Stmt; 0]);

        let clflushopt = decode_one(b"\x66\x0F\xAE\x38", 0).unwrap();
        assert_eq!(clflushopt.bytes_consumed, 4);
        assert_eq!(clflushopt.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(
            decode_one(b"\x0F\xAE\x30", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xAE))
        );
        assert_eq!(
            decode_one(b"\xF3\x0F\xAE\x38", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xAE))
        );
    }

    #[test]
    fn decode_mov_ri_rax() {
        // mov rax, 0x42 (48 B8 42 00 00 00 00 00 00 00)
        let d = decode_one(b"\x48\xB8\x42\x00\x00\x00\x00\x00\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 10);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x42,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_r8_i8() {
        let d = decode_one(b"\xB1\x7F", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x7F,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );

        let d = decode_one(b"\x41\xB1\x80", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::R9,
                size: OpSize::I8,
                ..
            })
        ));
    }

    #[test]
    fn decode_mov_ri_operand_override_uses_imm16() {
        let d = decode_one(b"\x66\xB8\x34\x12", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1234,
                        size: OpSize::I16,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I16,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_ri_rex_b_extends_opcode_register() {
        let d = decode_one(b"\x49\xB8\x78\x56\x34\x12\x00\x00\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 10);
        assert_eq!(
            d.stmts[1],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::R8,
                    value: 0,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_mov_ri_imm64_covers_all_sixteen_registers() {
        // B8+rd with REX.W (and REX.B for the high eight) must reach every GPR.
        const REGS: [Gpr; 16] = [
            Gpr::Rax,
            Gpr::Rcx,
            Gpr::Rdx,
            Gpr::Rbx,
            Gpr::Rsp,
            Gpr::Rbp,
            Gpr::Rsi,
            Gpr::Rdi,
            Gpr::R8,
            Gpr::R9,
            Gpr::R10,
            Gpr::R11,
            Gpr::R12,
            Gpr::R13,
            Gpr::R14,
            Gpr::R15,
        ];
        for (idx, expected) in REGS.into_iter().enumerate() {
            // REX prefix: 0x48 (W) for low 8, 0x49 (W|B) for high 8.
            let rex = if idx < 8 { 0x48u8 } else { 0x49u8 };
            let opcode = 0xB8u8 + (idx as u8 & 0x7);
            let bytes = [rex, opcode, 0x42, 0, 0, 0, 0, 0, 0, 0];
            let d = decode_one(&bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 10, "reg idx {idx}");
            assert_eq!(
                d.stmts.last().unwrap().op,
                Op::StoreReg(StoreReg {
                    reg: expected,
                    value: 0,
                    size: OpSize::I64,
                }),
                "reg idx {idx}",
            );
        }
    }

    #[test]
    fn decode_mov_ri_imm32_without_rex_w_uses_i32_store() {
        // B8+rd, no REX.W, no 0x66 => MOV r32, imm32 (zero-extends to 64).
        let d = decode_one(b"\xB8\xEF\xBE\xAD\xDE", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0xDEAD_BEEF,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );

        // REX.B selects r13d; still an I32 store.
        let d = decode_one(b"\x41\xBD\x01\x00\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts.last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::R13,
                value: 0,
                size: OpSize::I32,
            }),
        );
    }

    #[test]
    fn decode_mov_rm32_imm32_register_form() {
        // C7 /0 without REX.W => MOV r/m32, imm32 (no sign-extension to 64).
        let d = decode_one(b"\xC7\xC1\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1234_5678,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_rm_imm_register_sign_extends_i64_imm32() {
        let d = decode_one(b"\x48\xC7\xC0\xFF\xFF\xFF\xFF", 0).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: u64::MAX,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn system_segment_store_uses_full_guest_pc_and_keeps_process_restrictions() {
        let code = [0x65, 0xc6, 5, 0x68, 0x0d, 0xc0, 2, 1];
        let pc = 0xffff_ffff_8134_9764;
        assert!(decode_one_at(&code, 0, pc).is_err());
        for i in 0..code.len() {
            assert_eq!(
                system_segment_mov_imm64(&code[..i], pc),
                Err(crate::DecodeError::Truncated)
            );
        }
        let d = system_segment_mov_imm64(&code, pc).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::Constant(Constant {
                value: 0xffff_ffff_83f4_a4d4,
                ..
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadSegBase(LoadSegBase {
                seg: SegmentReg::Gs
            })
        )));
        for invalid in [
            &[0xc6, 0, 1][..],
            &[0x2e, 0xc6, 0, 1],
            &[0x65, 0xc6, 0xc0, 1],
            &[0x65, 0xc6, 8, 1],
            &[0x65, 0xf0, 0xc6, 0, 1],
            &[0x65, 0xf3, 0xc6, 0, 1],
            &[0x65, 0x67, 0xc6, 0, 1],
        ] {
            assert!(system_segment_mov_imm64(invalid, pc).is_err());
        }
    }

    #[test]
    fn decode_mov_rm_imm_memory_byte_form() {
        let d = decode_one(b"\xC6\x00\x7F", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x7F,
                size: OpSize::I8
            })
        )));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreMem(StoreMem {
                size: OpSize::I8,
                ..
            })
        ));
    }

    #[test]
    fn decode_mov_rm_imm_rip_relative_uses_pc_after_the_immediate() {
        let d = decode_one_at(b"\xC6\x05\x16\x58\xD7\x00\x01", 0, 0x1_4008_9A41).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x1_40DF_F25E,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 1,
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_rm_imm_rejects_nonzero_group_subop() {
        let r = decode_one(b"\xC7\xC8\x01\x00\x00\x00", 0);
        assert_eq!(r.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0xC7));
    }

    #[test]
    fn decode_accumulator_add_immediate_stores_result() {
        let d = decode_one(b"\x48\x05\x34\x12\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x1234,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_accumulator_cmp_immediate_sets_flags_only() {
        let d = decode_one(b"\x3D\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_flag_side_effects(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x1234_5678,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::CmpFlags(CmpFlags {
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_accumulator_test_immediate_sets_alu_flags() {
        let d = decode_one(b"\xA8\x80", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::Clear);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x80,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::AluFlags(AluFlags {
                        op: BinOpKind::And,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_rm_r_reg() {
        // mov rax, rcx (48 89 C8)
        let d = decode_one(b"\x48\x89\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_rip_relative_store_uses_the_next_instruction_pc() {
        let d = decode_one_at(b"\x89\x05\xB3\x58\xD7\x00", 0, 0x1_4008_9A4F).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x1_40DF_F308,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 1,
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_rip_relative_i64_store_uses_prefixed_instruction_end() {
        // Exact Oh My Posh v30.6.3 instruction at 0x140020ab9:
        // mov qword ptr [0x140dff430], rsi
        let d = decode_one_at(b"\x48\x89\x35\x70\xE9\xDD\x00", 0, 0x1_4002_0AB9)
            .expect("decode RIP-relative qword store");
        assert_eq!(d.bytes_consumed, 7);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_40DF_F430,
                size: OpSize::I64,
            })
        )));
    }

    #[test]
    fn decode_sub_rip_relative_i64_uses_prefixed_instruction_end() {
        // Exact Oh My Posh v30.6.3 instruction at 0x140020ac0:
        // sub qword ptr [0x140dff438], rax
        let d = decode_one_at(b"\x48\x29\x05\x71\xE9\xDD\x00", 0, 0x1_4002_0AC0)
            .expect("decode RIP-relative qword subtraction");
        assert_eq!(d.bytes_consumed, 7);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_40DF_F438,
                size: OpSize::I64,
            })
        )));
    }

    #[test]
    fn decode_sub_register_from_rip_relative_i64_uses_instruction_end() {
        // Exact Oh My Posh v30.6.3 instruction at 0x140052af9:
        // sub rax, qword ptr [0x140dbb898]
        let d = decode_one_at(b"\x48\x2B\x05\x98\x8D\xD6\x00", 0, 0x1_4005_2AF9)
            .expect("decode RIP-relative qword source subtraction");
        assert_eq!(d.bytes_consumed, 7);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_40DB_B898,
                size: OpSize::I64,
            })
        )));
    }

    #[test]
    fn decode_mov_rm8_r8_reg() {
        let d = decode_one(b"\x88\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_moffs_to_acc_and_acc_to_moffs() {
        let load = decode_one(b"\x48\xA1\x78\x56\x34\x12\x00\x00\x00\x00", 0).unwrap();
        assert_eq!(load.bytes_consumed, 10);
        assert_eq!(
            load.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1234_5678,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let store = decode_one(b"\x67\xA2\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(store.bytes_consumed, 6);
        assert_eq!(
            store.stmts[0],
            Stmt::new(
                Some(0),
                Op::Constant(Constant {
                    value: 0x1234_5678,
                    size: OpSize::I64,
                }),
            )
        );
        assert!(matches!(
            store.stmts.last().unwrap().op,
            Op::StoreMem(StoreMem {
                addr: 0,
                value: 1,
                size: OpSize::I8,
            })
        ));
    }

    #[test]
    fn rex_b_xchg_with_r8_is_not_padding() {
        for (code, size) in [
            (&[0x41, 0x90][..], OpSize::I32),
            (&[0x66, 0x41, 0x90], OpSize::I16),
            (&[0x49, 0x90], OpSize::I64),
            (&[0x66, 0x49, 0x90], OpSize::I64),
        ] {
            let d = decode_one(code, 0).unwrap();
            assert_eq!(d.bytes_consumed, code.len());
            assert_eq!(d.stmts.len(), 4);
            assert!(matches!(&d.stmts[1].op,Op::LoadReg(r) if r.reg==Gpr::R8 && r.size==size));
            assert!(matches!(&d.stmts[3].op,Op::StoreReg(r) if r.reg==Gpr::R8 && r.value==0));
        }
        for code in [&[0x90][..], &[0x66, 0x90], &[0xf3, 0x90], &[0x40, 0x90]] {
            assert_eq!(
                decode_one(code, 0).unwrap().stmts,
                [] as [prisma_ir::Stmt; 0]
            );
        }
        assert!(decode_one(&[0xf0, 0x41, 0x90], 0).is_err());
    }

    #[test]
    fn decode_xchg_accumulator_opcode() {
        let d = decode_one(b"\x48\x91", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let d = decode_one(b"\x41\x91", 0).unwrap();
        assert!(matches!(
            d.stmts[1].op,
            Op::LoadReg(LoadReg { reg: Gpr::R9, .. })
        ));
    }

    #[test]
    fn decode_xchg_byte_register_form() {
        let d = decode_one(b"\x86\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_xchg_rip_relative_counts_prefix_and_displacement() {
        let bytes = [0, 0x48, 0x87, 0x05, 0xf9, 0xff, 0xff, 0xff];
        let d = decode_one_at(&bytes, 1, 0xffff_ffff_83ae_0815).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::Constant(Constant {
                value: 0xffff_ffff_83ae_0815,
                ..
            })
        )));
    }

    #[test]
    fn decode_xchg_memory_form() {
        let d = decode_one(b"\x48\x87\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::AtomicXchg(AtomicXchg {
                addr: 1,
                value: 0,
                size: OpSize::I64,
            })
        )));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rcx,
                value: 2,
                size: OpSize::I64,
            })
        ));
        assert!(!d
            .stmts
            .iter()
            .any(|stmt| matches!(stmt.op, Op::LoadMem(_) | Op::StoreMem(_))));
    }

    #[test]
    fn decode_xchg_byte_memory_is_implicitly_atomic() {
        for bytes in [&b"\x86\x1A"[..], &b"\x40\x86\x32"[..]] {
            let d = decode_one(bytes, 0).unwrap();
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::AtomicXchg(AtomicXchg {
                    size: OpSize::I8,
                    ..
                })
            )));
            assert!(!d
                .stmts
                .iter()
                .any(|stmt| matches!(stmt.op, Op::LoadMem(_) | Op::StoreMem(_))));
        }
    }

    #[test]
    fn decode_xlat_loads_byte_from_rbx_plus_al_into_al() {
        let d = decode_one(b"\xD7", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Extend(Extend {
                        value: 0,
                        from_size: OpSize::I8,
                        to_size: OpSize::I64,
                        is_signed: false,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 2,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::LoadMem(LoadMem {
                        addr: 3,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 4,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_fnop_as_noop() {
        let d = decode_one(b"\xD9\xD0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(d.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(decode_one(b"\xD9", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xD9\xD1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xD9))
        );
        assert_eq!(
            decode_one(b"\x66\xD9\xD0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xD9))
        );
    }

    #[test]
    fn decode_fnclex_and_fninit_as_noops() {
        let fnclex = decode_one(b"\xDB\xE2", 0).unwrap();
        assert_eq!(fnclex.bytes_consumed, 2);
        assert_eq!(fnclex.stmts, [] as [prisma_ir::Stmt; 0]);

        let fninit = decode_one(b"\xDB\xE3", 0).unwrap();
        assert_eq!(fninit.bytes_consumed, 2);
        assert_eq!(fninit.stmts, [] as [prisma_ir::Stmt; 0]);

        assert_eq!(decode_one(b"\xDB", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xDB\xE4", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xDB))
        );
        assert_eq!(
            decode_one(b"\x66\xDB\xE3", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xDB))
        );
    }

    #[test]
    fn decode_lodsb_loads_byte_from_rsi_and_advances_rsi() {
        let d = decode_one(b"\xAC", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rsi,
                        value: 4,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_stosb_stores_al_to_rdi_and_advances_rdi() {
        let d = decode_one(b"\xAA", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 0,
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdi,
                        value: 4,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_scasb_compares_al_with_rdi_byte_and_advances_rdi() {
        let d = decode_one(b"\xAE", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::CmpFlags(CmpFlags {
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 4,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdi,
                        value: 5,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_cmpsb_compares_rsi_byte_with_rdi_byte_and_advances_both() {
        let d = decode_one(b"\xA6", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::LoadMem(LoadMem {
                        addr: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::CmpFlags(CmpFlags {
                        lhs: 2,
                        rhs: 3,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(6),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 5,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rsi,
                        value: 6,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(8),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 5,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdi,
                        value: 8,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_movsb_copies_rsi_byte_to_rdi_byte_and_advances_both() {
        let d = decode_one(b"\xA4", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdi,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 1,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 4,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rsi,
                        value: 5,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(7),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 4,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdi,
                        value: 7,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_string_full_width_forms_use_operand_size_and_step() {
        let movsq = decode_one(b"\x48\xA5", 0).unwrap();
        assert_eq!(movsq.bytes_consumed, 2);
        assert!(matches!(
            movsq.stmts[2].op,
            Op::LoadMem(LoadMem {
                size: OpSize::I64,
                ..
            })
        ));
        assert!(matches!(
            movsq.stmts[4].op,
            Op::Constant(Constant {
                value: 8,
                size: OpSize::I64,
            })
        ));

        let lodsw = decode_one(b"\x66\xAD", 0).unwrap();
        assert_eq!(lodsw.bytes_consumed, 2);
        assert!(matches!(
            lodsw.stmts[1].op,
            Op::LoadMem(LoadMem {
                size: OpSize::I16,
                ..
            })
        ));
        assert!(matches!(
            lodsw.stmts[3].op,
            Op::Constant(Constant {
                value: 2,
                size: OpSize::I64,
            })
        ));

        let stosq = decode_one(b"\x48\xAB", 0).unwrap();
        assert_eq!(stosq.bytes_consumed, 2);
        assert!(matches!(
            stosq.stmts[2].op,
            Op::StoreMem(StoreMem {
                size: OpSize::I64,
                ..
            })
        ));

        let scasw = decode_one(b"\x66\xAF", 0).unwrap();
        assert_eq!(scasw.bytes_consumed, 2);
        assert!(matches!(
            scasw.stmts[3].op,
            Op::CmpFlags(CmpFlags {
                size: OpSize::I16,
                ..
            })
        ));

        let cmpsd = decode_one(b"\xA7", 0).unwrap();
        assert_eq!(cmpsd.bytes_consumed, 1);
        assert!(matches!(
            cmpsd.stmts[4].op,
            Op::CmpFlags(CmpFlags {
                size: OpSize::I32,
                ..
            })
        ));
    }

    #[test]
    fn decode_rep_movsq_and_stosq_as_bounded_pc_aware_ops() {
        let movs = decode_one_at(b"\xF3\x48\xA5", 0, 0x1_4001_5c3e).unwrap();
        assert_eq!(movs.bytes_consumed, 3);
        assert_eq!(
            movs.stmts,
            vec![Stmt::new(
                None,
                Op::RepMovs(RepMovs {
                    size: OpSize::I64,
                    reverse: false,
                    pc_of_rep: 0x1_4001_5c3e,
                    pc_after_rep: 0x1_4001_5c41,
                })
            )]
        );

        let stos = decode_one_at(b"\xF3\x48\xAB", 0, 0x1_4002_0000).unwrap();
        assert_eq!(stos.bytes_consumed, 3);
        assert!(matches!(
            stos.stmts.as_slice(),
            [Stmt {
                op: Op::RepStos(RepStos {
                    size: OpSize::I64,
                    pc_of_rep: 0x1_4002_0000,
                    pc_after_rep: 0x1_4002_0003,
                    ..
                }),
                ..
            }]
        ));

        assert!(decode_one(b"\xF2\x48\xA5", 0).is_err());
        assert!(decode_one(b"\x67\xF3\x48\xA5", 0).is_err());
    }

    #[test]
    fn decode_sign_extend_accumulator_opcode() {
        let cdqe = decode_one(b"\x48\x98", 0).unwrap();
        assert_eq!(cdqe.bytes_consumed, 2);
        assert_eq!(
            cdqe.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Extend(Extend {
                        value: 0,
                        from_size: OpSize::I32,
                        to_size: OpSize::I64,
                        is_signed: true,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let cwde = decode_one(b"\x98", 0).unwrap();
        assert!(matches!(
            cwde.stmts[1].op,
            Op::Extend(Extend {
                from_size: OpSize::I16,
                to_size: OpSize::I32,
                ..
            })
        ));

        let cbw = decode_one(b"\x66\x98", 0).unwrap();
        assert!(matches!(
            cbw.stmts[1].op,
            Op::Extend(Extend {
                from_size: OpSize::I8,
                to_size: OpSize::I16,
                ..
            })
        ));
    }

    #[test]
    fn decode_sign_extend_accumulator_to_dx_opcode() {
        let cqo = decode_one(b"\x48\x99", 0).unwrap();
        assert_eq!(cqo.bytes_consumed, 2);
        assert_eq!(
            cqo.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 63,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sar,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdx,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let cdq = decode_one(b"\x99", 0).unwrap();
        assert!(matches!(
            cdq.stmts[2].op,
            Op::BinOp(BinOp {
                op: BinOpKind::Sar,
                size: OpSize::I32,
                ..
            })
        ));

        let cwd = decode_one(b"\x66\x99", 0).unwrap();
        assert!(matches!(
            cwd.stmts[2].op,
            Op::BinOp(BinOp {
                op: BinOpKind::Sar,
                size: OpSize::I16,
                ..
            })
        ));
    }

    #[test]
    fn decode_mov_r_rm_reg_honors_rex_extensions() {
        // mov r9, r8 (4D 8B C8): REX.W + REX.R extends reg, REX.B extends r/m.
        let d = decode_one(b"\x4D\x8B\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::R8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::R9,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_rip_relative_load_uses_the_next_instruction_pc() {
        let d = decode_one_at(b"\x4C\x8B\x0D\xE6\x0E\x00\x00", 0, 0x1_4000_14BB).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1_4000_23A8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::R9,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_mov_r8_rm8_reg_and_memory() {
        let reg = decode_one(b"\x8A\xC1", 0).unwrap();
        assert_eq!(reg.bytes_consumed, 2);
        assert_eq!(
            reg.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );

        let mem = decode_one(b"\x8A\x08", 0).unwrap();
        assert_eq!(mem.bytes_consumed, 2);
        assert!(mem.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I8,
                ..
            })
        )));
        assert!(matches!(
            mem.stmts.last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rcx,
                size: OpSize::I8,
                ..
            })
        ));
    }

    #[test]
    fn decode_mov_from_gs_absolute_adds_the_segment_base() {
        let d = decode_one(b"\x65\x48\x8B\x04\x25\x30\x00\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 9);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x30,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadSegBase(LoadSegBase {
                        seg: SegmentReg::Gs,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::LoadMem(LoadMem {
                        addr: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 3,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_movdqa_store_preserves_the_full_xmm_value() {
        let d = decode_one(b"\x66\x0F\x7F\x44\x24\x20", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                result: Some(0),
                op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),
            })
        ));
        assert!(matches!(
            d.stmts.last(),
            Some(Stmt {
                result: None,
                op: Op::StoreVec(StoreVec { value: 0, .. }),
            })
        ));
    }

    #[test]
    fn decode_movdqu_load_and_store_accept_f3_prefix() {
        // Exact Oh My Posh load at 0x140016d79: MOVDQU xmm12, [rsp].
        let load = decode_one(b"\xF3\x44\x0F\x6F\x24\x24", 0).unwrap();
        assert_eq!(load.bytes_consumed, 6);
        assert!(load
            .stmts
            .iter()
            .any(|stmt| matches!(stmt.op, Op::LoadVec(_))));
        assert!(matches!(
            load.stmts.last(),
            Some(Stmt {
                op: Op::StoreVecReg(StoreVecReg { xmm_index: 12, .. }),
                ..
            })
        ));

        let store = decode_one(b"\xF3\x44\x0F\x7F\x64\x24\x10", 0).unwrap();
        assert_eq!(store.bytes_consumed, 7);
        assert!(matches!(
            store.stmts.first(),
            Some(Stmt {
                op: Op::LoadVecReg(LoadVecReg { xmm_index: 12 }),
                ..
            })
        ));
        assert!(matches!(
            store.stmts.last(),
            Some(Stmt {
                op: Op::StoreVec(_),
                ..
            })
        ));

        assert_eq!(
            decode_one(b"\xF2\x0F\x6F\xC0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x6F))
        );
    }

    #[test]
    fn decode_movaps_store_preserves_the_full_xmm_value() {
        let d = decode_one(b"\x0F\x29\xB4\x24\x50\x40\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                result: Some(0),
                op: Op::LoadVecReg(LoadVecReg { xmm_index: 6 }),
            })
        ));
        assert!(matches!(
            d.stmts.last(),
            Some(Stmt {
                result: None,
                op: Op::StoreVec(StoreVec { value: 0, .. }),
            })
        ));
    }

    #[test]
    fn decode_movups_store_honors_rex_xmm_extension() {
        let d = decode_one(b"\x44\x0F\x11\x3B", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                result: Some(0),
                op: Op::LoadVecReg(LoadVecReg { xmm_index: 15 }),
            })
        ));
        assert!(matches!(
            d.stmts.last(),
            Some(Stmt {
                result: None,
                op: Op::StoreVec(StoreVec { value: 0, .. }),
            })
        ));
    }

    #[test]
    fn decode_movdqa_rip_relative_load_uses_the_next_instruction_pc() {
        let d = decode_one_at(b"\x66\x0F\x6F\x05\x10\x00\x00\x00", 0, 0x1_4000_1000).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1_4000_1018,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(Some(1), Op::LoadVec(LoadVec { addr: 0 })),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 1,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_pshufd_register_broadcast_matches_oh_my_posh() {
        let decoded = decode_one_at(b"\x66\x0F\x70\xC0\x00", 0, 0x1_4001_6d32).unwrap();
        assert_eq!(decoded.bytes_consumed, 5);
        assert_eq!(
            decoded.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),),
                Stmt::new(
                    Some(1),
                    Op::VecShuffle32x4(VecShuffle32x4 { src: 0, control: 0 }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 1,
                    }),
                ),
            ]
        );
        assert_eq!(
            decode_one(b"\x0F\x70\xC0\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x70))
        );
    }

    #[test]
    fn decode_punpcklbw_self_matches_oh_my_posh() {
        let decoded = decode_one_at(b"\x66\x0F\x60\xC0", 0, 0x1_4000_71fa).unwrap();
        assert_eq!(decoded.bytes_consumed, 4);
        assert_eq!(
            decoded.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(Some(1), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(
                    Some(2),
                    Op::VecUnpack(VecUnpack {
                        is_high: false,
                        lhs: 0,
                        rhs: 1,
                        lane: VecLane::B16,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 2,
                    }),
                ),
            ]
        );
        assert_eq!(
            decode_one(b"\x0F\x60\xC0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x60))
        );
    }

    #[test]
    fn decode_pshuflw_self_matches_oh_my_posh() {
        let decoded = decode_one_at(b"\xF2\x0F\x70\xC0\x00", 0, 0x1_4000_71fe).unwrap();
        assert_eq!(decoded.bytes_consumed, 5);
        assert_eq!(
            decoded.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(
                    Some(1),
                    Op::VecShuffleH4(VecShuffleH4 {
                        is_high: false,
                        src: 0,
                        control: 0,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 1,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn unsigned_byte_extrema_require_sse2_encoding() {
        for (byte, kind) in [(0xda, VecBinOpKind::UMin), (0xde, VecBinOpKind::UMax)] {
            let code = [0x66, 0x45, 0x0f, byte, 0x78, 0x50];
            let d = decode_one_at(&code, 0, 0x0045_4455).unwrap();
            assert_eq!(d.bytes_consumed, code.len());
            assert!(d
                .stmts
                .iter()
                .any(|stmt| matches!(&stmt.op, Op::LoadVec(_))));
            assert!(d.stmts.iter().any(|stmt| matches!(&stmt.op,
                Op::VecBinOp(VecBinOp {op, lane:VecLane::B16,..}) if *op == kind)));
            assert!(matches!(
                d.stmts.last().map(|s| &s.op),
                Some(Op::StoreVecReg(StoreVecReg { xmm_index: 15, .. }))
            ));
            for invalid in [
                &[15, byte, 0xc1][..],
                &[0x66, 15, byte],
                &[0xf0, 0x66, 15, byte, 0xc1],
                &[0xf3, 15, byte, 0xc1],
            ] {
                assert!(decode_one_at(invalid, 0, 0).is_err());
            }
        }
    }

    #[test]
    fn decode_pcmpeqb_and_pmovmskb_match_oh_my_posh() {
        let compare = decode_one_at(b"\x66\x0F\x74\xC1", 0, 0x1_4000_7208).unwrap();
        assert_eq!(compare.bytes_consumed, 4);
        assert!(matches!(
            compare.stmts.as_slice(),
            [
                Stmt {
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),
                    ..
                },
                Stmt {
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 1 }),
                    ..
                },
                Stmt {
                    op: Op::VecCmp(VecCmp {
                        kind: VecCmpKind::Eq,
                        lane: VecLane::B16,
                        ..
                    }),
                    ..
                },
                Stmt {
                    op: Op::StoreVecReg(StoreVecReg { xmm_index: 0, .. }),
                    ..
                }
            ]
        ));

        let mask = decode_one_at(b"\x66\x0F\xD7\xF0", 0, 0x1_4000_720c).unwrap();
        assert_eq!(mask.bytes_consumed, 4);
        assert!(matches!(
            mask.stmts.as_slice(),
            [
                Stmt {
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),
                    ..
                },
                Stmt {
                    op: Op::VecMaskMsb(VecMaskMsb { .. }),
                    ..
                },
                Stmt {
                    op: Op::StoreReg(StoreReg {
                        reg: Gpr::Rsi,
                        size: OpSize::I32,
                        ..
                    }),
                    ..
                }
            ]
        ));
    }

    #[test]
    fn decode_pshufd_rip_relative_uses_pc_after_imm8() {
        let decoded = decode_one_at(b"\x66\x0F\x70\x05\x20\x00\x00\x00\xE4", 0, 0x1000).unwrap();
        assert_eq!(decoded.bytes_consumed, 9);
        assert_eq!(
            decoded.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1029,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(Some(1), Op::LoadVec(LoadVec { addr: 0 })),
                Stmt::new(
                    Some(2),
                    Op::VecShuffle32x4(VecShuffle32x4 {
                        src: 1,
                        control: 0xE4,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 2,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn shuffle_two_sources_counts_immediate_in_rip_and_checks_prefixes() {
        let code = [0x66, 0x44, 15, 0xc6, 0x3d, 0x20, 0, 0, 0, 2];
        for n in 0..code.len() {
            assert!(decode_one_at(&code[..n], 0, 0x1000).is_err());
        }
        let d = decode_one_at(&code, 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 10);
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(s.op, Op::Constant(Constant { value: 0x102a, .. }))));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::VecShuffle2Src(VecShuffle2Src {
                is_pd: true,
                control: 2,
                ..
            })
        )));
        for p in [0xf0, 0xf2, 0xf3, 0x64, 0x67] {
            assert!(decode_one(&[p, 15, 0xc6, 0xc0, 1], 0).is_err());
        }
        for op in [0xd4, 0xf9, 0xfa, 0xfb, 0xfd] {
            assert!(decode_one(&[15, op, 0xc0], 0).is_err());
            assert!(decode_one(&[0x66, 15, op, 0xc0], 0).is_ok());
        }
    }

    #[test]
    fn decode_paddd_matches_oh_my_posh_register_form() {
        let decoded = decode_one(b"\x66\x0F\xFE\xC4", 0).unwrap();
        assert_eq!(decoded.bytes_consumed, 4);
        assert!(matches!(
            decoded.stmts.as_slice(),
            [
                Stmt {
                    result: Some(0),
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),
                },
                Stmt {
                    result: Some(1),
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 4 }),
                },
                Stmt {
                    result: Some(2),
                    op: Op::VecBinOp(VecBinOp {
                        op: VecBinOpKind::Add,
                        lhs: 0,
                        rhs: 1,
                        lane: VecLane::S4,
                    }),
                },
                Stmt {
                    result: None,
                    op: Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 2,
                    }),
                }
            ]
        ));
    }

    #[test]
    fn decode_byte_shifts_keeps_the_entire_count() {
        for (mr, left) in [(0xff, true), (0xdf, false)] {
            for count in [0, 7, 8, 15, 16, 255] {
                let code = [0x66, 0x41, 15, 0x73, mr, count];
                let d = decode_one(&code, 0).unwrap();
                assert_eq!(d.bytes_consumed, code.len());
                assert_eq!(d.stmts[0].op, Op::LoadVecReg(LoadVecReg { xmm_index: 15 }));
                assert_eq!(
                    d.stmts[1].op,
                    Op::VecShiftBytes(VecShiftBytes {
                        src: 0,
                        count,
                        is_left: left
                    })
                );
                assert_eq!(
                    d.stmts[2].op,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 15,
                        value: 1
                    })
                );
                assert!(decode_one(&code[..5], 0).is_err());
            }
        }
        for code in [
            [0x66, 15, 0x73, 0xd0, 1],
            [0x66, 15, 0x73, 0x18, 2],
            [0x66, 15, 0x72, 0xd8, 4],
        ] {
            assert!(decode_one(&code, 0).is_err());
        }
    }

    #[test]
    fn decode_pslld_and_psrld_match_oh_my_posh() {
        for (bytes, xmm_index, kind) in [
            (
                b"\x66\x41\x0F\x72\xF7\x10".as_slice(),
                15,
                VecShiftKind::ShiftL,
            ),
            (
                b"\x66\x41\x0F\x72\xD4\x10".as_slice(),
                12,
                VecShiftKind::LogicalShr,
            ),
        ] {
            let decoded = decode_one(bytes, 0).unwrap();
            assert_eq!(decoded.bytes_consumed, 6);
            assert!(matches!(
                decoded.stmts.as_slice(),
                [
                    Stmt {
                        result: Some(0),
                        op: Op::LoadVecReg(LoadVecReg { xmm_index: actual }),
                    },
                    Stmt {
                        result: Some(1),
                        op: Op::VecShiftImm(VecShiftImm {
                            kind: actual_kind,
                            src: 0,
                            count: 16,
                            lane: VecLane::S4,
                        }),
                    },
                    Stmt {
                        result: None,
                        op: Op::StoreVecReg(StoreVecReg {
                            xmm_index: stored,
                            value: 1,
                        }),
                    }
                ] if *actual == xmm_index && *stored == xmm_index && *actual_kind == kind
            ));
        }
    }

    #[test]
    fn plymouth_vector_encodings_require_complete_operands() {
        let cmp = [0xf2, 15, 0xc2, 0xd0, 2];
        for end in 0..cmp.len() {
            assert_eq!(
                decode_one(&cmp[..end], 0),
                Err(crate::DecodeError::Truncated)
            );
        }
        let d = decode_one(&cmp, 0).unwrap();
        assert!(
            matches!(&d.stmts[2].op,Op::VecFpCompare(c) if c.pred==VecFpCmpPred::Le && !c.is_packed && c.size==FpSize::F64)
        );
        for opcode in [0x10, 0x11, 0x28, 0x29, 0x54, 0x55, 0x56, 0x57] {
            let d = decode_one(&[0x66, 15, opcode, 0xd9], 0).unwrap();
            assert_eq!(d.bytes_consumed, 4);
            assert!(matches!(d.stmts.last().unwrap().op, Op::StoreVecReg(_)));
        }
        for opcode in [0x28, 0x29, 0x54, 0x55, 0x56, 0x57] {
            assert!(decode_one(&[0xf2, 15, opcode, 0xd9], 0).is_err());
        }
    }

    #[test]
    fn decode_xorps_rex_extended_registers() {
        let d = decode_one(b"\x45\x0F\x57\xFF", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 15 }),),
                Stmt::new(Some(1), Op::LoadVecReg(LoadVecReg { xmm_index: 15 }),),
                Stmt::new(
                    Some(2),
                    Op::VecBinOp(VecBinOp {
                        op: VecBinOpKind::Xor,
                        lhs: 0,
                        rhs: 1,
                        lane: VecLane::B16,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 15,
                        value: 2,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_pxor_matches_oh_my_posh_extended_register_form() {
        let decoded = decode_one(b"\x66\x44\x0F\xEF\xE0", 0).unwrap();
        assert_eq!(decoded.bytes_consumed, 5);
        assert!(matches!(
            decoded.stmts.as_slice(),
            [
                Stmt {
                    result: Some(0),
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 12 }),
                },
                Stmt {
                    result: Some(1),
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),
                },
                Stmt {
                    result: Some(2),
                    op: Op::VecBinOp(VecBinOp {
                        op: VecBinOpKind::Xor,
                        lhs: 0,
                        rhs: 1,
                        lane: VecLane::B16,
                    }),
                },
                Stmt {
                    result: None,
                    op: Op::StoreVecReg(StoreVecReg {
                        xmm_index: 12,
                        value: 2,
                    }),
                }
            ]
        ));
    }

    #[test]
    fn decode_cvtsi2sd_matches_oh_my_posh_i64_form() {
        let decoded = decode_one(b"\xF2\x48\x0F\x2A\xC2", 0).unwrap();
        assert_eq!(decoded.bytes_consumed, 5);
        assert!(matches!(
            decoded.stmts.as_slice(),
            [
                Stmt {
                    result: Some(0),
                    op: Op::LoadReg(LoadReg {
                        reg: Gpr::Rdx,
                        size: OpSize::I64,
                    }),
                },
                Stmt {
                    result: Some(1),
                    op: Op::IntToFpScalar(IntToFpScalar {
                        value: 0,
                        int_size: OpSize::I64,
                        fp_size: FpSize::F64,
                    }),
                },
                Stmt {
                    result: None,
                    op: Op::StoreVecReg(StoreVecReg {
                        xmm_index: 0,
                        value: 1,
                    }),
                }
            ]
        ));
    }

    #[test]
    fn decode_scalar_double_arithmetic_matches_oh_my_posh() {
        for (opcode, op) in [
            (0x58, VecFpBinOpKind::Add),
            (0x59, VecFpBinOpKind::Mul),
            (0x5C, VecFpBinOpKind::Sub),
            (0x5E, VecFpBinOpKind::Div),
        ] {
            let decoded = decode_one(&[0xF2, 0x0F, opcode, 0xC2], 0).unwrap();
            assert_eq!(decoded.bytes_consumed, 4);
            assert!(decoded.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::VecFpScalarBinOp(VecFpScalarBinOp {
                    op: actual,
                    lhs: 0,
                    rhs: 1,
                    size: FpSize::F64,
                }) if actual == op
            )));
        }
    }

    #[test]
    fn decode_cvttsd2si_matches_oh_my_posh_i32_form() {
        let decoded = decode_one(b"\xF2\x0F\x2C\xC0", 0).unwrap();
        assert_eq!(decoded.bytes_consumed, 4);
        assert!(matches!(
            decoded.stmts.as_slice(),
            [
                Stmt {
                    result: Some(0),
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }),
                },
                Stmt {
                    result: Some(1),
                    op: Op::FpToIntScalar(FpToIntScalar {
                        value: 0,
                        fp_size: FpSize::F64,
                        int_size: OpSize::I32,
                    }),
                },
                Stmt {
                    result: None,
                    op: Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I32,
                    }),
                }
            ]
        ));
    }

    #[test]
    fn scalar_store_uses_only_the_low_lane_at_the_requested_address() {
        // MOVSD [rsp+8], xmm0 in decimal.NewFromFloat.
        let d = decode_one_at(b"\xf2\x0f\x11\x44\x24\x08", 0, 0x1_4041_9045).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert!(matches!(
            d.stmts.as_slice(),
            [
                Stmt { result: Some(base), op: Op::LoadReg(LoadReg { reg: Gpr::Rsp, .. }) },
                Stmt { result: Some(offset), op: Op::Constant(Constant { value: 8, .. }) },
                Stmt { result: Some(dst), op: Op::BinOp(BinOp { op: BinOpKind::Add, lhs, rhs, .. }) },
                Stmt { result: Some(vector), op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }) },
                Stmt { result: Some(bits), op: Op::GprFromXmm(GprFromXmm { value, size: OpSize::I64 }) },
                Stmt { result: None, op: Op::StoreMem(StoreMem { addr, value: stored, size: OpSize::I64 }) }
            ] if base == lhs && offset == rhs && vector == value && bits == stored && dst == addr
        ));
        let single = decode_one_at(b"\xf3\x44\x0f\x11\x0d\xf0\xff\xff\xff", 0, 0x1000).unwrap();
        assert_eq!(single.bytes_consumed, 9);
        assert!(matches!(
            single.stmts.as_slice(),
            [
                Stmt {
                    result: Some(0),
                    op: Op::Constant(Constant { value: 0xff9, .. })
                },
                Stmt {
                    result: Some(1),
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 9 })
                },
                Stmt {
                    result: Some(2),
                    op: Op::GprFromXmm(GprFromXmm {
                        value: 1,
                        size: OpSize::I32
                    })
                },
                Stmt {
                    result: None,
                    op: Op::StoreMem(StoreMem {
                        addr: 0,
                        value: 2,
                        size: OpSize::I32
                    })
                }
            ]
        ));
        for invalid in [
            b"\xf2\x0f\x11\xc1".as_slice(),
            b"\xf0\xf3\x0f\x11\x08",
            b"\xf2\x0f\x11\x44\x24",
        ] {
            assert!(decode_one(invalid, 0).is_err());
        }
    }

    #[test]
    fn decode_movsd_memory_load_zeroes_the_upper_half() {
        let d = decode_one(b"\xF2\x0F\x10\x44\x24\x28", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert!(matches!(
            d.stmts.as_slice(),
            [.., Stmt { result: Some(scalar), op: Op::LoadMem(LoadMem { size: OpSize::I64, .. }) }, Stmt { result: Some(vector), op: Op::XmmFromGpr(XmmFromGpr { value, size: OpSize::I64 }) }, Stmt { result: None, op: Op::StoreVecReg(StoreVecReg { xmm_index: 0, value: stored }) }]
            if scalar == value && vector == stored
        ));
    }

    #[test]
    fn decode_xmm_half_loads_preserve_direction_size_and_rip() {
        let bytes = [0xf3, 0x44, 15, 0x7e, 0x05, 8, 0, 0, 0];
        let d = decode_one_at(&bytes, 0, 0x2000).unwrap();
        assert_eq!(d.bytes_consumed, 9);
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(s.op,Op::Constant(ref c) if c.value==0x2011)));
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(s.op,Op::LoadMem(ref x) if x.size==OpSize::I64)));
        assert!(matches!(&d.stmts.last().unwrap().op,Op::StoreVecReg(x) if x.xmm_index==8));
        let h = decode_one(&[15, 0x16, 0x44, 0x24, 0x18], 0).unwrap();
        assert_eq!(h.bytes_consumed, 5);
        assert!(h
            .stmts
            .iter()
            .any(|s| matches!(s.op,Op::VecUnpack(ref x) if x.lane==VecLane::D2 && !x.is_high)));
        for i in 0..bytes.len() {
            assert!(matches!(
                decode_one(&bytes[..i], 0),
                Err(crate::DecodeError::Truncated)
            ));
        }
        for bad in [
            &[0xf0, 15, 0x16, 0][..],
            &[0x66, 15, 0x16, 0xc1],
            &[0xf2, 15, 0x16, 0],
            &[0xf3, 15, 0x16, 0],
            &[0xf2, 15, 0x7e, 0],
            &[0xf3, 0x66, 15, 0x7e, 0xc1],
            &[15, 0xdb, 0xc1],
            &[15, 0xeb, 0xc1],
        ] {
            assert!(decode_one(bad, 0).is_err(), "{bad:x?}");
        }
    }

    #[test]
    fn pandn_reads_extended_registers_once_and_requires_sse2_prefix() {
        let code = [0x66, 0x44, 15, 0xdf, 0xc7];
        for i in 0..code.len() {
            assert_eq!(
                decode_one(&code[..i], 0),
                Err(crate::DecodeError::Truncated)
            );
        }
        for bad in [
            &[15, 0xdf, 0xc7][..],
            &[0xf3, 15, 0xdf, 0xc7],
            &[0xf0, 0x66, 15, 0xdf, 0xc7],
        ] {
            assert!(decode_one(bad, 0).is_err());
        }
        let d = decode_one(&code, 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert!(matches!(
            d.stmts.as_slice(),
            [
                Stmt {
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 8 }),
                    ..
                },
                Stmt {
                    op: Op::LoadVecReg(LoadVecReg { xmm_index: 7 }),
                    ..
                },
                Stmt {
                    op: Op::VecBinOp(VecBinOp {
                        op: VecBinOpKind::AndNot,
                        ..
                    }),
                    ..
                },
                Stmt {
                    op: Op::StoreVecReg(StoreVecReg { xmm_index: 8, .. }),
                    ..
                }
            ]
        ));
    }

    #[test]
    fn movntdq_only_stores_to_memory() {
        let d = decode_one_at(&[0x66, 0x44, 0x0f, 0xe7, 0x05, 0, 0, 0, 0], 0, 0x3027).unwrap();
        assert_eq!(d.bytes_consumed, 9);
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(s.op,Op::LoadVecReg(ref r) if r.xmm_index==8)));
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(s.op,Op::Constant(ref c) if c.value==0x3030)));
        assert!(matches!(&d.stmts.last().unwrap().op, Op::StoreVec(_)));
        for bad in [
            &[15, 0xe7, 7][..],
            &[0xf3, 15, 0xe7, 7],
            &[0x66, 15, 0xe7, 0xc1],
            &[0xf0, 0x66, 15, 0xe7, 7],
        ] {
            assert!(decode_one(bad, 0).is_err(), "{bad:x?}");
        }
    }

    #[test]
    fn decode_movq_extended_gpr_to_xmm() {
        let d = decode_one(b"\x66\x49\x0F\x6E\xD0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::R8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::XmmFromGpr(XmmFromGpr {
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreVecReg(StoreVecReg {
                        xmm_index: 2,
                        value: 1,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_movq_xmm_to_gpr() {
        let d = decode_one(b"\x66\x48\x0F\x7E\xCA", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 1 }),),
                Stmt::new(
                    Some(1),
                    Op::GprFromXmm(GprFromXmm {
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdx,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn movhlps_selects_source_high_then_destination_high_and_rejects_wrong_prefixes() {
        let d = decode_one(&[15, 0x12, 0xf3], 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts[0].op,
            Op::LoadVecReg(LoadVecReg { xmm_index: 3 })
        ));
        assert!(matches!(
            d.stmts[1].op,
            Op::LoadVecReg(LoadVecReg { xmm_index: 6 })
        ));
        assert!(
            matches!(d.stmts[2].op,Op::VecUnpack(VecUnpack{lhs,rhs,is_high:true,lane:VecLane::D2}) if Some(lhs)==d.stmts[0].result && Some(rhs)==d.stmts[1].result)
        );
        assert!(matches!(
            d.stmts[3].op,
            Op::StoreVecReg(StoreVecReg { xmm_index: 6, .. })
        ));
        for p in [0x66, 0xf0, 0xf2, 0xf3] {
            assert!(decode_one(&[p, 15, 0x12, 0xf3], 0).is_err());
        }
        assert!(decode_one(&[15, 0x12], 0).is_err());
        let mem = decode_one(&[15, 0x12, 0], 0).unwrap();
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn mov_pd_half_reads_one_qword_and_preserves_the_other() {
        for (op, lane_idx) in [(0x12, 0), (0x16, 1)] {
            let bytes = [0x66, 0x44, 15, op, 0x3d, 0, 0, 0, 0];
            let d = decode_one_at(&bytes, 0, 0x1000).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadMem(LoadMem {
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(!d.stmts.iter().any(|s| matches!(s.op, Op::LoadVec(_))));
            assert!(d.stmts.iter().any(|s|matches!(s.op,Op::VecInsertLane(VecInsertLane{lane:VecLane::D2,lane_idx:i,..}) if i==lane_idx)));
            assert!(matches!(
                d.stmts.last().map(|s| &s.op),
                Some(Op::StoreVecReg(StoreVecReg { xmm_index: 15, .. }))
            ));
            assert!(decode_one(&bytes[..8], 0).is_err());
            assert!(decode_one(&[0x66, 15, op, 0xc0], 0).is_err());
        }
    }

    #[test]
    fn decode_movq_xmm_to_memory() {
        let d = decode_one(b"\x66\x0F\xD6\x41\x20", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert!(matches!(
            d.stmts.as_slice(),
            [
                Stmt { result: Some(vector), op: Op::LoadVecReg(LoadVecReg { xmm_index: 0 }) },
                Stmt { result: Some(scalar), op: Op::GprFromXmm(GprFromXmm { value, size: OpSize::I64 }) },
                ..,
                Stmt { result: None, op: Op::StoreMem(StoreMem { value: stored, size: OpSize::I64, .. }) },
            ] if vector == value && scalar == stored
        ));
    }

    #[test]
    fn scalar_single_memory_operands_read_only_the_requested_width() {
        for (code, expected) in [
            (&[15, 0x2e, 0][..], OpSize::I32),
            (&[0x66, 15, 0x2e, 0], OpSize::I64),
            (&[0xf3, 15, 0x2a, 0], OpSize::I32),
            (&[0xf3, 0x48, 15, 0x2a, 0], OpSize::I64),
            (&[0xf3, 0x48, 15, 0x2c, 0], OpSize::I32),
            (&[0xf3, 15, 0x5e, 0], OpSize::I32),
            (&[0xf2, 15, 0x5e, 0], OpSize::I64),
        ] {
            for i in 0..code.len() {
                assert_eq!(
                    decode_one(&code[..i], 0),
                    Err(crate::DecodeError::Truncated)
                );
            }
            let d = decode_one(code, 0).unwrap();
            assert_eq!(d.bytes_consumed, code.len());
            assert!(d
                .stmts
                .iter()
                .any(|s| matches!(&s.op,Op::LoadMem(m) if m.size==expected)));
            assert!(!d.stmts.iter().any(|s| matches!(s.op, Op::LoadVec(_))));
        }
    }

    #[test]
    fn decode_ucomisd_register_form_writes_fp_flags() {
        let d = decode_one(b"\x66\x0F\x2E\xC0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(Some(1), Op::LoadVecReg(LoadVecReg { xmm_index: 0 })),
                Stmt::new(
                    None,
                    Op::WriteFlagsFp(WriteFlagsFp {
                        lhs: 0,
                        rhs: 1,
                        size: FpSize::F64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn addr32_lea_counts_prefixes_and_never_loads_memory() {
        let code = [0x67, 0x48, 0x8d, 0x15, 0xf0, 0xff, 0xff, 0xff];
        for end in 0..code.len() {
            assert_eq!(
                decode_one(&code[..end], 0),
                Err(crate::DecodeError::Truncated)
            );
        }
        let d = decode_one_at(&code, 0, 0x1_0000_0004).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert!(matches!(&d.stmts[0].op,Op::Constant(c) if c.value==0xffff_fffc));
        assert!(matches!(&d.stmts[2].op,Op::BinOp(op) if op.op==BinOpKind::And));
        assert!(!d
            .stmts
            .iter()
            .any(|s| matches!(s.op, Op::LoadMem(_) | Op::StoreMem(_))));
        for bad in [
            &[0x67, 0x8d, 0xd1][..],
            &[0xf0, 0x67, 0x8d, 0x11],
            &[0x67, 0x66, 0x8d, 0x11],
        ] {
            assert!(decode_one(bad, 0).is_err());
        }
    }

    #[test]
    fn decode_lea_stores_effective_address_without_loading_memory() {
        let d = decode_one(b"\x48\x8D\x41\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_lea_rip_relative_uses_the_next_instruction_pc() {
        let d = decode_one_at(b"\x48\x8D\x0D\x7D\x0D\x00\x00", 0, 0x1_4000_1424).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1_4000_21A8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_lea_supports_default_32_bit_destination() {
        let d = decode_one(b"\x8D\x41\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts.last().unwrap(),
            &Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    value: 2,
                    size: OpSize::I32,
                }),
            )
        );
    }

    #[test]
    fn decode_lea_rejects_16_bit_destination_and_register_form() {
        let operand_override = decode_one(b"\x66\x8D\x41\x08", 0);
        assert_eq!(
            operand_override.unwrap_err(),
            crate::DecodeError::UnsupportedOpcode(0x8D)
        );
        let reg_form = decode_one(b"\x48\x8D\xC1", 0);
        assert_eq!(
            reg_form.unwrap_err(),
            crate::DecodeError::UnsupportedOpcode(0x8D)
        );
    }

    #[test]
    fn decode_add_r_rm() {
        // add rax, rcx (48 01 C8)
        let d = decode_one(b"\x48\x01\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::AluFlags(AluFlags {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_alu_byte_register_forms() {
        let rm_r = decode_one(b"\x00\xC8", 0).unwrap();
        assert_eq!(rm_r.bytes_consumed, 2);
        assert_eq!(
            rm_r.stmts[2],
            Stmt::new(
                Some(2),
                Op::BinOp(BinOp {
                    op: BinOpKind::Add,
                    lhs: 1,
                    rhs: 0,
                    size: OpSize::I8,
                }),
            )
        );
        // rm_r ADD now appends the implicit AluFlags after the StoreReg.
        assert!(matches!(
            rm_r.stmts[3].op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I8,
                ..
            })
        ));
        assert!(rm_r.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::AluFlags(AluFlags {
                op: BinOpKind::Add,
                size: OpSize::I8,
                ..
            })
        )));
        assert!(rm_r.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv {
                carry: RflagsCarryMode::ArmCarry,
                ..
            })
        )));

        // r_rm direction now also publishes RFLAGS after the StoreReg.
        let r_rm = decode_one(b"\x02\xC1", 0).unwrap();
        assert_eq!(r_rm.bytes_consumed, 2);
        assert_eq!(
            without_flag_side_effects(&r_rm.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
        assert_rflags_publish(&r_rm.stmts, RflagsCarryMode::ArmCarry);
    }

    #[test]
    fn decode_logical_and_sub_byte_forms() {
        let cases = [
            (b"\x08\xC8".as_slice(), BinOpKind::Or),
            (b"\x0A\xC1".as_slice(), BinOpKind::Or),
            (b"\x20\xC8".as_slice(), BinOpKind::And),
            (b"\x22\xC1".as_slice(), BinOpKind::And),
            (b"\x28\xC8".as_slice(), BinOpKind::Sub),
            (b"\x2A\xC1".as_slice(), BinOpKind::Sub),
            (b"\x30\xC8".as_slice(), BinOpKind::Xor),
            (b"\x32\xC1".as_slice(), BinOpKind::Xor),
        ];

        for (bytes, op) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::BinOp(BinOp {
                    op: actual,
                    size: OpSize::I8,
                    ..
                }) if actual == op
            )));
        }
    }

    #[test]
    fn decode_logical_and_cmp_r_rm_full_width_forms() {
        let cases = [
            (b"\x48\x0B\xC1".as_slice(), BinOpKind::Or),
            (b"\x48\x23\xC1".as_slice(), BinOpKind::And),
            (b"\x48\x33\xC1".as_slice(), BinOpKind::Xor),
        ];

        for (bytes, op) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert_eq!(
                d.stmts[2],
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                )
            );
            assert!(matches!(
                d.stmts[3].op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I64,
                    ..
                })
            ));
            assert_rflags_publish(&d.stmts, RflagsCarryMode::Clear);
        }

        let cmp = decode_one(b"\x48\x3B\xC1", 0).unwrap();
        assert_eq!(cmp.bytes_consumed, 3);
        assert!(cmp.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::CmpFlags(CmpFlags {
                lhs: 0,
                rhs: 1,
                size: OpSize::I64,
            })
        )));
        assert_rflags_publish(&cmp.stmts, RflagsCarryMode::InvertArmCarry);
    }

    #[test]
    fn decode_cmp_byte_forms() {
        let rm_r = decode_one(b"\x38\xC8", 0).unwrap();
        assert_eq!(rm_r.bytes_consumed, 2);
        assert!(rm_r.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::CmpFlags(CmpFlags {
                lhs: 1,
                rhs: 0,
                size: OpSize::I8,
            })
        )));
        assert_rflags_publish(&rm_r.stmts, RflagsCarryMode::InvertArmCarry);

        let r_rm = decode_one(b"\x3A\xC1", 0).unwrap();
        assert_eq!(r_rm.bytes_consumed, 2);
        assert!(r_rm.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::CmpFlags(CmpFlags {
                lhs: 0,
                rhs: 1,
                size: OpSize::I8,
            })
        )));
        assert_rflags_publish(&r_rm.stmts, RflagsCarryMode::InvertArmCarry);
    }

    #[test]
    fn decode_add_rm_imm8_sign_extended() {
        // add rax, 0x10 (48 83 C0 10)
        let d = decode_one(b"\x48\x83\xC0\x10", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_sub_rm_imm8() {
        // sub rax, 0x10 (48 83 E8 10)
        let d = decode_one(b"\x48\x83\xE8\x10", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts[2],
            Stmt::new(
                Some(2),
                Op::BinOp(BinOp {
                    op: BinOpKind::Sub,
                    lhs: 1,
                    rhs: 0,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_sub_rsp_imm8_does_not_consume_a_sib_byte() {
        // Register-direct rm=4 names RSP. It does not introduce a SIB byte.
        let d = decode_one(b"\x48\x83\xEC\x20", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                result: Some(0),
                op: Op::Constant(Constant {
                    value: 0x20,
                    size: OpSize::I64,
                }),
            })
        ));
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt,
            Stmt {
                op: Op::LoadReg(LoadReg {
                    reg: Gpr::Rsp,
                    size: OpSize::I64,
                }),
                ..
            }
        )));
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt,
            Stmt {
                op: Op::StoreReg(StoreReg {
                    reg: Gpr::Rsp,
                    size: OpSize::I64,
                    ..
                }),
                ..
            }
        )));
    }

    #[test]
    fn decode_logical_rm_imm8() {
        let cases = [
            (b"\x48\x83\xC8\x10".as_slice(), BinOpKind::Or),
            (b"\x48\x83\xE0\x10".as_slice(), BinOpKind::And),
            (b"\x48\x83\xF0\x10".as_slice(), BinOpKind::Xor),
        ];

        for (bytes, op) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 4);
            assert_eq!(
                d.stmts[2],
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                )
            );
        }
    }

    #[test]
    fn decode_adc_sbb_rm_imm8_real_carry() {
        let cases = [
            (b"\x48\x83\xD0\x10".as_slice(), false),
            (b"\x48\x83\xD8\x10".as_slice(), true),
        ];

        for (bytes, from_sub) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 4);
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
            assert_rflags_bits_publish(&d.stmts);
            assert!(d.stmts.iter().any(|s| matches!(
                &s.op,
                Op::ReadCarryOut(ReadCarryOut {
                    from_sub: actual,
                    ..
                }) if *actual == from_sub
            )));
            let destination_index = d
                .stmts
                .iter()
                .position(|stmt| {
                    matches!(
                        &stmt.op,
                        Op::StoreReg(StoreReg {
                            reg: Gpr::Rax,
                            size: OpSize::I64,
                            ..
                        })
                    )
                })
                .expect("ADC/SBB must publish RAX");
            let rflags_index = d
                .stmts
                .iter()
                .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromBits(_)))
                .expect("ADC/SBB must publish RFLAGS");
            assert!(destination_index < rflags_index);
        }
    }

    #[test]
    fn decode_adc_sbb_accumulator_immediate_real_carry() {
        let cases = [
            (b"\x14\x10".as_slice(), false, OpSize::I8, 2),
            (
                b"\x48\x15\x10\x00\x00\x00".as_slice(),
                false,
                OpSize::I64,
                6,
            ),
            (b"\x1C\x10".as_slice(), true, OpSize::I8, 2),
            (b"\x48\x1D\x10\x00\x00\x00".as_slice(), true, OpSize::I64, 6),
        ];

        for (bytes, from_sub, size, consumed) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, consumed);
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
            assert_rflags_bits_publish(&d.stmts);
            assert!(d.stmts.iter().any(|s| matches!(
                &s.op,
                Op::ReadCarryOut(ReadCarryOut {
                    from_sub: actual,
                    ..
                }) if *actual == from_sub
            )));
            let destination_index = d
                .stmts
                .iter()
                .position(|stmt| {
                    matches!(
                        &stmt.op,
                        Op::StoreReg(StoreReg {
                            reg: Gpr::Rax,
                            size: actual,
                            ..
                        }) if *actual == size
                    )
                })
                .expect("ADC/SBB must publish RAX");
            let rflags_index = d
                .stmts
                .iter()
                .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromBits(_)))
                .expect("ADC/SBB must publish RFLAGS");
            assert!(destination_index < rflags_index);
        }
    }

    #[test]
    fn decode_adc_sbb_reverse_register_forms_real_carry() {
        let cases = [
            (b"\x12\xC1".as_slice(), false, OpSize::I8),
            (b"\x48\x13\xC1".as_slice(), false, OpSize::I64),
            (b"\x1A\xC1".as_slice(), true, OpSize::I8),
            (b"\x48\x1B\xC1".as_slice(), true, OpSize::I64),
        ];

        for (bytes, from_sub, size) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
            assert_rflags_bits_publish(&d.stmts);
            assert!(d.stmts.iter().any(|s| matches!(
                &s.op,
                Op::ReadCarryOut(ReadCarryOut {
                    from_sub: actual,
                    ..
                }) if *actual == from_sub
            )));
            let destination_index = d
                .stmts
                .iter()
                .position(|stmt| {
                    matches!(
                        &stmt.op,
                        Op::StoreReg(StoreReg {
                            reg: Gpr::Rax,
                            size: actual,
                            ..
                        }) if *actual == size
                    )
                })
                .expect("ADC/SBB must publish RAX");
            let rflags_index = d
                .stmts
                .iter()
                .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromBits(_)))
                .expect("ADC/SBB must publish RFLAGS");
            assert!(destination_index < rflags_index);
        }
    }

    #[test]
    fn decode_adc_sbb_reverse_memory_forms_real_carry() {
        let cases = [
            (b"\x48\x13\x00".as_slice(), false),
            (b"\x48\x1B\x00".as_slice(), true),
        ];

        for (bytes, from_sub) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadMem(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
            assert_rflags_bits_publish(&d.stmts);
            assert!(matches!(
                d.stmts.iter().find_map(|stmt| match &stmt.op {
                    Op::ReadCarryOut(carry) => Some(carry),
                    _ => None,
                }),
                Some(ReadCarryOut {
                    from_sub: actual,
                    ..
                }) if *actual == from_sub
            ));
        }
    }

    #[test]
    fn decode_adc_sbb_rm_r_real_carry() {
        // adc rax, rcx (48 11 C8): real carry — LoadCarry, two Adds, two
        // ReadCarryOut, an Or, StoreCarry, StoreReg.
        let adc = decode_one(b"\x48\x11\xC8", 0).unwrap();
        assert_eq!(adc.bytes_consumed, 3);
        assert!(adc.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
        assert!(adc.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
        assert_rflags_bits_publish(&adc.stmts);
        assert!(adc.stmts.iter().any(|s| matches!(
            &s.op,
            Op::ReadCarryOut(ReadCarryOut {
                from_sub: false,
                ..
            })
        )));
        // sbb uses from_sub = true.
        let sbb = decode_one(b"\x48\x19\xC8", 0).unwrap();
        assert_rflags_bits_publish(&sbb.stmts);
        assert!(sbb
            .stmts
            .iter()
            .any(|s| matches!(&s.op, Op::ReadCarryOut(ReadCarryOut { from_sub: true, .. }))));
    }

    #[test]
    fn decode_adc_sbb_memory_dest_forms_real_carry() {
        let cases = [
            (b"\x48\x11\x08".as_slice(), false, 3),     // adc [rax], rcx
            (b"\x48\x19\x08".as_slice(), true, 3),      // sbb [rax], rcx
            (b"\x48\x83\x10\x10".as_slice(), false, 4), // adc [rax], imm8
            (b"\x48\x83\x18\x10".as_slice(), true, 4),  // sbb [rax], imm8
        ];

        for (bytes, from_sub, consumed) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, consumed);
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadMem(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
            assert_rflags_bits_publish(&d.stmts);
            let destination_index = d
                .stmts
                .iter()
                .position(|stmt| matches!(&stmt.op, Op::StoreMem(_)))
                .expect("ADC/SBB must publish memory destination");
            let rflags_index = d
                .stmts
                .iter()
                .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromBits(_)))
                .expect("ADC/SBB must publish RFLAGS");
            assert!(destination_index < rflags_index);
            assert!(d.stmts.iter().any(|s| matches!(
                &s.op,
                Op::ReadCarryOut(ReadCarryOut {
                    from_sub: actual,
                    ..
                }) if *actual == from_sub
            )));
        }
    }

    #[test]
    fn decode_cmp_rm_imm8_sets_flags_without_store() {
        let d = decode_one(b"\x48\x83\xF8\x10", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::CmpFlags(CmpFlags {
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_cmp_rm_r_register_form_uses_cmp_flags() {
        let d = decode_one(b"\x48\x39\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::CmpFlags(CmpFlags {
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_cmp_rm_r_rip_relative_uses_next_instruction_pc() {
        let d = decode_one_at(b"\x48\x39\x15\x39\x01\xCC\x00", 0, 0x1_4006_5ED0).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_40D2_6010,
                size: OpSize::I64,
            })
        )));
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn compare_and_test_resolve_the_entire_rip_relative_operand() {
        for (opcode, prefix, size) in [
            (0x3a, &[][..], OpSize::I8),
            (0x38, &[][..], OpSize::I8),
            (0x84, &[][..], OpSize::I8),
            (0x3b, &[0x66], OpSize::I16),
            (0x85, &[0x66], OpSize::I16),
            (0x3b, &[], OpSize::I32),
            (0x85, &[], OpSize::I32),
            (0x3b, &[0x48], OpSize::I64),
            (0x39, &[0x48], OpSize::I64),
            (0x85, &[0x48], OpSize::I64),
        ] {
            for disp in [0x01d9_3968_i32, -100] {
                let code = [&[0xcc][..], prefix, &[opcode, 0x3d], &disp.to_le_bytes()].concat();
                let pc = 0xffff_ffff_8147_4069u64;
                let d = decode_one_at(&code, 1, pc).unwrap();
                assert_eq!(d.bytes_consumed, code.len() - 1);
                let expected = pc
                    .wrapping_add(d.bytes_consumed as u64)
                    .wrapping_add_signed(i64::from(disp));
                let load = d
                    .stmts
                    .iter()
                    .find_map(|s| match &s.op {
                        Op::LoadMem(x) => Some(x),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(load.size, size);
                assert!(d.stmts.iter().any(|s| s.result == Some(load.addr)
                    && matches!(s.op,Op::Constant(Constant{value,..}) if value==expected)));
                assert!(d
                    .stmts
                    .iter()
                    .all(|s| !matches!(s.op, Op::StoreMem(_) | Op::StoreReg(_))));
            }
        }
    }

    #[test]
    fn decode_group1_imm8_honors_rm_register_and_rex_b() {
        let add = decode_one(b"\x48\x83\xC3\x10", 0).unwrap();
        assert_eq!(add.bytes_consumed, 4);
        assert_eq!(
            add.stmts[1],
            Stmt::new(
                Some(1),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rbx,
                    size: OpSize::I64,
                }),
            )
        );
        assert_eq!(
            add.stmts[3],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rbx,
                    value: 2,
                    size: OpSize::I64,
                }),
            )
        );
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);

        let cmp = decode_one(b"\x49\x83\xFB\x10", 0).unwrap();
        assert_eq!(cmp.bytes_consumed, 4);
        assert_eq!(
            cmp.stmts[1],
            Stmt::new(
                Some(1),
                Op::LoadReg(LoadReg {
                    reg: Gpr::R11,
                    size: OpSize::I64,
                }),
            )
        );
        assert!(cmp.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::CmpFlags(CmpFlags {
                lhs: 1,
                rhs: 0,
                size: OpSize::I64,
            })
        )));
        assert_rflags_publish(&cmp.stmts, RflagsCarryMode::InvertArmCarry);
    }

    #[test]
    fn decode_group1_80_byte_immediate_register() {
        let d = decode_one(b"\x80\xC0\x7F", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x7F,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group1_81_sign_extends_i64_immediate() {
        let d = decode_one(b"\x48\x81\xC0\xFF\xFF\xFF\xFF", 0).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert_eq!(
            d.stmts[0],
            Stmt::new(
                Some(0),
                Op::Constant(Constant {
                    value: u64::MAX,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_group1_81_cmp_memory_full_immediate() {
        let d = decode_one(b"\x81\x38\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::CmpFlags(CmpFlags {
                size: OpSize::I32,
                ..
            })
        )));
    }

    #[test]
    fn decode_group1_81_register_direct_matrix() {
        // 81 /digit id over a register: mirrors the 0x83 group but with a full
        // imm32. /2 ADC and /3 SBB use real-carry tests above.
        let cases: [(u8, BinOpKind); 5] = [
            (0, BinOpKind::Add), // ADD
            (1, BinOpKind::Or),  // OR
            (4, BinOpKind::And), // AND
            (5, BinOpKind::Sub), // SUB
            (6, BinOpKind::Xor), // XOR
        ];
        for (digit, op) in cases {
            // REX.W, 0x81, modrm = 11 <digit> 000 (rax), imm32 = 0x1234.
            let modrm = 0xC0 | (digit << 3);
            let bytes = [0x48, 0x81, modrm, 0x34, 0x12, 0x00, 0x00];
            let d = decode_one(&bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 7, "digit {digit}");
            // Emission order: imm Constant (ref 0), dst LoadReg (ref 1),
            // BinOp{lhs: dst, rhs: imm} (ref 2), StoreReg.
            assert_eq!(
                d.stmts[0],
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1234,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit} imm32"
            );
            assert_eq!(
                d.stmts[1],
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit} loads dst"
            );
            assert_eq!(
                d.stmts[2],
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit} binop"
            );
            assert_eq!(
                d.stmts[3],
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit} stores result"
            );
            assert_rflags_publish(&d.stmts, rflags_carry_mode_for_alu(op).unwrap());
        }
    }

    #[test]
    fn decode_group1_81_cmp_register_sets_flags_only() {
        // cmp rbx, 0x1234  (48 81 FB 34 12 00 00 -> /7 over rbx)
        let d = decode_one(b"\x48\x81\xFB\x34\x12\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1234,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::CmpFlags(CmpFlags {
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_accumulator_immediate_opcode_matrix() {
        // opcode -> (is_byte, BinOpKind) for the ALU accumulator-immediate set,
        // excluding CMP/TEST and ADC/SBB, which take dedicated paths.
        let cases: [(u8, bool, BinOpKind); 8] = [
            (0x04, true, BinOpKind::Add),  // ADD al, imm8
            (0x05, false, BinOpKind::Add), // ADD eax, imm32
            (0x0C, true, BinOpKind::Or),   // OR  al, imm8
            (0x0D, false, BinOpKind::Or),  // OR  eax, imm32
            (0x24, true, BinOpKind::And),  // AND al, imm8
            (0x2C, true, BinOpKind::Sub),  // SUB al, imm8
            (0x34, true, BinOpKind::Xor),  // XOR al, imm8
            (0x35, false, BinOpKind::Xor), // XOR eax, imm32
        ];
        for (opcode, is_byte, op) in cases {
            let (bytes, consumed, size): (Vec<u8>, usize, OpSize) = if is_byte {
                (vec![opcode, 0x10], 2, OpSize::I8)
            } else {
                (vec![opcode, 0x34, 0x12, 0x00, 0x00], 5, OpSize::I32)
            };
            let d = decode_one(&bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, consumed, "opcode {opcode:#x}");
            assert_eq!(
                d.stmts[0],
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size
                    })
                ),
                "opcode {opcode:#x} loads rax"
            );
            assert_eq!(
                d.stmts[2],
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op,
                        lhs: 0,
                        rhs: 1,
                        size,
                    }),
                ),
                "opcode {opcode:#x} binop"
            );
            assert_eq!(
                &d.stmts[3],
                &Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size,
                    }),
                ),
                "opcode {opcode:#x} stores rax"
            );
            assert_rflags_publish(&d.stmts, rflags_carry_mode_for_alu(op).unwrap());
        }
    }

    #[test]
    fn double_shift_immediate_requires_registers_and_a_full_count() {
        let d = decode_one(b"\x4d\x0f\xa4\xd1\x0d", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert!(matches!(
            d.stmts[0].op,
            Op::LoadReg(LoadReg { reg: Gpr::R9, .. })
        ));
        assert!(matches!(
            d.stmts[1].op,
            Op::LoadReg(LoadReg { reg: Gpr::R10, .. })
        ));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreRflagsFromBits(StoreRflagsFromBits {
                pf: Some(_),
                af: None,
                ..
            })
        ));
        assert_eq!(
            decode_one(b"\x0f\xac\xc8", 0),
            Err(crate::DecodeError::Truncated)
        );
        for bytes in [
            &b"\x0f\xa4\x08\x01"[..],
            b"\x66\x0f\xac\xc8\x01",
            b"\xf0\x0f\xa4\xc8\x01",
        ] {
            assert!(matches!(
                decode_one(bytes, 0),
                Err(crate::DecodeError::UnsupportedOpcode(_))
            ));
        }
    }

    #[test]
    fn decode_group2_imm8_shift_register() {
        let d = decode_one(b"\x48\xC1\xE0\x03", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 3,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group2_byte_imm8_shift_register() {
        let d = decode_one(b"\xC0\xE0\x03", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 3,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group2_imm8_memory_ror() {
        let d = decode_one(b"\x48\xC1\x0B\x04", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::BinOp(BinOp {
                op: BinOpKind::Ror,
                ..
            })
        )));
        assert!(matches!(d.stmts.last().unwrap().op, Op::StoreMem(_)));
    }

    #[test]
    fn decode_group2_imm8_rejects_unsupported_subop() {
        let r = decode_one(b"\xC1\xF0\x01", 0);
        assert_eq!(r.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0xC1));
    }

    #[test]
    fn decode_group2_one_count_shift_register() {
        let d = decode_one(b"\x48\xD1\xE8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shr,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group2_cl_count_shift_register() {
        let d = decode_one(b"\x48\xD3\xE0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts[0],
            Stmt::new(
                Some(0),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rcx,
                    size: OpSize::I8,
                }),
            )
        );
        assert!(matches!(
            d.stmts[2].op,
            Op::BinOp(BinOp {
                op: BinOpKind::Shl,
                rhs: 0,
                ..
            })
        ));
    }

    #[test]
    fn decode_group2_non_carry_matrix_registers_and_memory() {
        #[derive(Clone, Copy)]
        enum Count {
            One,
            Imm(u64),
            Cl,
        }

        let cases = [
            (
                "rol_al_one",
                &b"\xD0\xC0"[..],
                BinOpKind::Rol,
                OpSize::I8,
                false,
                Count::One,
            ),
            (
                "ror_ax_imm",
                &b"\x66\xC1\xC8\x03"[..],
                BinOpKind::Ror,
                OpSize::I16,
                false,
                Count::Imm(3),
            ),
            (
                "shl_eax_cl",
                &b"\xD3\xE0"[..],
                BinOpKind::Shl,
                OpSize::I32,
                false,
                Count::Cl,
            ),
            (
                "shr_qword_mem_one",
                &b"\x48\xD1\x28"[..],
                BinOpKind::Shr,
                OpSize::I64,
                true,
                Count::One,
            ),
            (
                "sar_dword_mem_cl",
                &b"\xD3\x38"[..],
                BinOpKind::Sar,
                OpSize::I32,
                true,
                Count::Cl,
            ),
            (
                "rol_byte_mem_imm",
                &b"\xC0\x00\x04"[..],
                BinOpKind::Rol,
                OpSize::I8,
                true,
                Count::Imm(4),
            ),
            (
                "ror_word_mem_one",
                &b"\x66\xD1\x08"[..],
                BinOpKind::Ror,
                OpSize::I16,
                true,
                Count::One,
            ),
            (
                "shl_qword_mem_imm",
                &b"\x48\xC1\x20\x04"[..],
                BinOpKind::Shl,
                OpSize::I64,
                true,
                Count::Imm(4),
            ),
            (
                "shr_byte_mem_cl",
                &b"\xD2\x28"[..],
                BinOpKind::Shr,
                OpSize::I8,
                true,
                Count::Cl,
            ),
        ];

        for (name, prog, op, size, is_mem, count) in cases {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "{name}: bytes consumed");
            assert!(
                d.stmts.iter().any(|stmt| matches!(
                    stmt.op,
                    Op::BinOp(BinOp {
                        op: actual_op,
                        size: actual_size,
                        ..
                    }) if actual_op == op && actual_size == size
                )),
                "{name}: expected {op:?} binop at {size:?}"
            );
            match count {
                Count::One => assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::Constant(Constant {
                            value: 1,
                            size: OpSize::I8
                        })
                    )),
                    "{name}: expected count-one constant"
                ),
                Count::Imm(value) => assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::Constant(Constant {
                            value: actual_value,
                            size: OpSize::I8
                        }) if actual_value == value
                    )),
                    "{name}: expected imm8 count {value}"
                ),
                Count::Cl => assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::LoadReg(LoadReg {
                            reg: Gpr::Rcx,
                            size: OpSize::I8
                        })
                    )),
                    "{name}: expected CL count load"
                ),
            }
            if is_mem {
                assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::LoadMem(LoadMem {
                            size: actual_size,
                            ..
                        }) if actual_size == size
                    )),
                    "{name}: expected memory load"
                );
                assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::StoreMem(StoreMem {
                            size: actual_size,
                            ..
                        }) if actual_size == size
                    )),
                    "{name}: expected memory store"
                );
            } else {
                assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::LoadReg(LoadReg {
                            size: actual_size,
                            ..
                        }) if actual_size == size
                    )),
                    "{name}: expected register load"
                );
                assert!(
                    d.stmts.iter().any(|stmt| matches!(
                        stmt.op,
                        Op::StoreReg(StoreReg {
                            size: actual_size,
                            ..
                        }) if actual_size == size
                    )),
                    "{name}: expected register store"
                );
            }
        }
    }

    #[test]
    fn decode_group1_imm8_supports_memory_operands() {
        let add = decode_one(b"\x48\x83\x03\x10", 0).unwrap();
        assert_eq!(add.bytes_consumed, 4);
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&add.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadMem(LoadMem {
                        addr: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 2,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 1,
                        value: 3,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let cmp = decode_one(b"\x48\x83\x3B\x10", 0).unwrap();
        assert_eq!(cmp.bytes_consumed, 4);
        assert_rflags_publish(&cmp.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&cmp.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadMem(LoadMem {
                        addr: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::CmpFlags(CmpFlags {
                        lhs: 2,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group1_imm8_supports_logical_memory_operands() {
        for (bytes, op) in [
            (&b"\x48\x83\x0B\x10"[..], BinOpKind::Or),
            (&b"\x48\x83\x23\x10"[..], BinOpKind::And),
            (&b"\x48\x83\x33\x10"[..], BinOpKind::Xor),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 4);
            assert_rflags_publish(&d.stmts, RflagsCarryMode::Clear);
            assert_eq!(
                without_flag_side_effects(&d.stmts),
                vec![
                    Stmt::new(
                        Some(0),
                        Op::Constant(Constant {
                            value: 0x10,
                            size: OpSize::I64,
                        }),
                    ),
                    Stmt::new(
                        Some(1),
                        Op::LoadReg(LoadReg {
                            reg: Gpr::Rbx,
                            size: OpSize::I64,
                        }),
                    ),
                    Stmt::new(
                        Some(2),
                        Op::LoadMem(LoadMem {
                            addr: 1,
                            size: OpSize::I64,
                        }),
                    ),
                    Stmt::new(
                        Some(3),
                        Op::BinOp(BinOp {
                            op,
                            lhs: 2,
                            rhs: 0,
                            size: OpSize::I64,
                        }),
                    ),
                    Stmt::new(
                        None,
                        Op::StoreMem(StoreMem {
                            addr: 1,
                            value: 3,
                            size: OpSize::I64,
                        }),
                    ),
                ]
            );
        }
    }

    #[test]
    fn decode_group1_imm8_sign_extends_memory_disp8_and_imm8() {
        let add = decode_one(b"\x48\x83\x43\xF8\xF0", 0).unwrap();
        assert_eq!(add.bytes_consumed, 5);
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&add.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0xffff_ffff_ffff_fff0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 0xffff_ffff_ffff_fff8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::LoadMem(LoadMem {
                        addr: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 4,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 3,
                        value: 5,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group1_imm8_supports_sib_disp_memory_operands() {
        let add = decode_one(b"\x48\x83\x44\x88\x7F\x10", 0).unwrap();
        assert_eq!(add.bytes_consumed, 6);
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&add.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 4,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(6),
                    Op::Constant(Constant {
                        value: 0x7f,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(7),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 5,
                        rhs: 6,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(8),
                    Op::LoadMem(LoadMem {
                        addr: 7,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(9),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 8,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 7,
                        value: 9,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group1_imm8_supports_sib_cmp_memory_operands() {
        let cmp = decode_one(b"\x48\x83\x7C\x88\x7F\x10", 0).unwrap();
        assert_eq!(cmp.bytes_consumed, 6);
        assert_rflags_publish(&cmp.stmts, RflagsCarryMode::InvertArmCarry);
        let normalized = without_rflags_publish(&cmp.stmts);
        assert!(normalized.iter().any(|stmt| matches!(
            stmt.op,
            Op::LoadMem(LoadMem {
                addr: 7,
                size: OpSize::I64,
            })
        )));
        assert!(normalized.iter().any(|stmt| matches!(
            stmt.op,
            Op::CmpFlags(CmpFlags {
                lhs: 8,
                rhs: 0,
                size: OpSize::I64,
            })
        )));
    }

    #[test]
    fn decode_group1_imm8_supports_disp32_memory_operands() {
        let add = decode_one(b"\x48\x83\x83\x20\x00\x00\x00\x10", 0).unwrap();
        assert_eq!(add.bytes_consumed, 8);
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&add.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 0x20,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::LoadMem(LoadMem {
                        addr: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 4,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 3,
                        value: 5,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group1_imm8_supports_rex_x_b_sib_memory_operands() {
        let add = decode_one(b"\x4B\x83\x44\x88\x20\x10", 0).unwrap();
        assert_eq!(add.bytes_consumed, 6);
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&add.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::R9,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::R8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 4,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(6),
                    Op::Constant(Constant {
                        value: 0x20,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(7),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 5,
                        rhs: 6,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(8),
                    Op::LoadMem(LoadMem {
                        addr: 7,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(9),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 8,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 7,
                        value: 9,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group1_imm8_supports_rip_relative_memory_operands() {
        let add = decode_one_at(b"\x48\x83\x05\x34\x12\x00\x00\x10", 0, 0x1000).unwrap();
        assert_eq!(add.bytes_consumed, 8);
        assert_rflags_publish(&add.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&add.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x10,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x223c,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadMem(LoadMem {
                        addr: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 2,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 1,
                        value: 3,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        for (bytes, op) in [
            (
                &b"\x48\x83\x0D\x34\x12\x00\x00\x10"[..],
                Some(BinOpKind::Or),
            ),
            (
                &b"\x48\x83\x25\x34\x12\x00\x00\x10"[..],
                Some(BinOpKind::And),
            ),
            (
                &b"\x48\x83\x35\x34\x12\x00\x00\x10"[..],
                Some(BinOpKind::Xor),
            ),
            (&b"\x48\x83\x3D\x34\x12\x00\x00\x10"[..], None),
        ] {
            let d = decode_one_at(bytes, 0, 0x1000).unwrap();
            assert_eq!(d.bytes_consumed, 8);
            assert_eq!(
                d.stmts[1],
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x223c,
                        size: OpSize::I64,
                    }),
                )
            );
            if let Some(op) = op {
                assert!(d.stmts.iter().any(|stmt| matches!(
                    stmt.op,
                    Op::BinOp(BinOp {
                        op: actual,
                        lhs: 2,
                        rhs: 0,
                        size: OpSize::I64,
                    }) if actual == op
                )));
            } else {
                assert!(d.stmts.iter().any(|stmt| matches!(
                    stmt.op,
                    Op::CmpFlags(CmpFlags {
                        lhs: 2,
                        rhs: 0,
                        size: OpSize::I64,
                    })
                )));
            }
        }
    }

    #[test]
    fn decode_add_r_rm_sib_disp8_consumes_full_modrm_path() {
        // add rax, qword [rax + rcx*4 + 0x7f]
        let d = decode_one(b"\x48\x03\x44\x88\x7F", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_flag_side_effects(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 4,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(6),
                    Op::Constant(Constant {
                        value: 0x7f,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(7),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 5,
                        rhs: 6,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(8),
                    Op::LoadMem(LoadMem {
                        addr: 7,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(9),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 8,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 9,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_push_pop() {
        // push rax (50), pop rbx (5B)
        let push = decode_one(b"\x50", 0).unwrap();
        let pop = decode_one(b"\x5B", 0).unwrap();
        assert_eq!(push.bytes_consumed, 1);
        assert_eq!(pop.bytes_consumed, 1);
        assert_eq!(
            push.stmts[0],
            Stmt::new(
                Some(0),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rax,
                    size: OpSize::I64,
                }),
            )
        );
        assert_eq!(
            push.stmts[1],
            Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: -8 }))
        );
        assert_eq!(
            pop.stmts[2],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rbx,
                    value: 1,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn pop_rsp_keeps_loaded_pointer_but_pop_r12_increments() {
        for code in [
            &[0x5c][..],
            &[0x8f, 0xc4],
            &[0x41, 0x5c],
            &[0x41, 0x8f, 0xc4],
        ] {
            let pop = decode_one(code, 0).unwrap();
            let extended = code[0] == 0x41;
            let dst = if extended { Gpr::R12 } else { Gpr::Rsp };
            assert!(matches!(pop.stmts[2].op,Op::StoreReg(StoreReg{reg,..}) if reg==dst));
            assert_eq!(
                pop.stmts
                    .iter()
                    .filter(|s| matches!(s.op, Op::RspAdjust(_)))
                    .count(),
                usize::from(extended)
            );
        }
    }

    #[test]
    fn decode_pop_rm() {
        let reg = decode_one(b"\x8F\xC0", 0).unwrap();
        assert_eq!(reg.bytes_consumed, 2);
        assert_eq!(
            reg.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: 8 })),
            ]
        );

        let mem = decode_one(b"\x8F\x00", 0).unwrap();
        assert_eq!(mem.bytes_consumed, 2);
        assert!(matches!(
            mem.stmts[mem.stmts.len() - 2].op,
            Op::StoreMem(StoreMem {
                value: 1,
                size: OpSize::I64,
                ..
            })
        ));
        assert_eq!(
            decode_one(b"\x8F\xC8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x8F))
        );
    }

    #[test]
    fn decode_push_pop_honor_rex_b() {
        let push = decode_one(b"\x41\x50", 0).unwrap();
        let pop = decode_one(b"\x41\x58", 0).unwrap();
        assert_eq!(push.bytes_consumed, 2);
        assert_eq!(pop.bytes_consumed, 2);
        assert_eq!(
            push.stmts[0],
            Stmt::new(
                Some(0),
                Op::LoadReg(LoadReg {
                    reg: Gpr::R8,
                    size: OpSize::I64,
                }),
            )
        );
        assert_eq!(
            pop.stmts[2],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::R8,
                    value: 1,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_push_imm8_sign_extends_and_stores_on_stack() {
        let d = decode_one(b"\x6A\xFF", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: u64::MAX,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: -8 })),
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 2,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_push_imm32_sign_extends_and_stores_on_stack() {
        let d = decode_one(b"\x68\x34\x12\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts[0],
            Stmt::new(
                Some(0),
                Op::Constant(Constant {
                    value: 0x1234,
                    size: OpSize::I64,
                }),
            )
        );
        assert!(matches!(d.stmts.last().unwrap().op, Op::StoreMem(_)));
    }

    #[test]
    fn decode_movsx() {
        // movsx rax, byte [rcx] (48 0F BE 01)
        let d = decode_one(b"\x48\x0F\xBE\x01", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts[1],
            Stmt::new(
                Some(1),
                Op::LoadMem(LoadMem {
                    addr: 0,
                    size: OpSize::I8,
                }),
            )
        );
        assert_eq!(
            d.stmts[2],
            Stmt::new(
                Some(2),
                Op::Extend(Extend {
                    value: 1,
                    from_size: OpSize::I8,
                    to_size: OpSize::I64,
                    is_signed: true,
                }),
            )
        );
    }

    #[test]
    fn decode_movzx_movsx_rip_relative_use_next_instruction_pc() {
        let movzx = decode_one_at(b"\x0F\xB6\x05\xEF\xC1\xD0\x00", 0, 0x1_4001_FF92).unwrap();
        assert_eq!(movzx.bytes_consumed, 7);
        assert!(movzx.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_40D2_C188,
                size: OpSize::I64,
            })
        )));

        let movsx = decode_one_at(b"\x0F\xBE\x05\x20\x00\x00\x00", 0, 0x1_4001_0000).unwrap();
        assert_eq!(movsx.bytes_consumed, 7);
        assert!(movsx.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_4001_0027,
                size: OpSize::I64,
            })
        )));
    }

    #[test]
    fn decode_movzx_without_rex_w_extends_to_i32() {
        let d = decode_one(b"\x0F\xB6\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Extend(Extend {
                        value: 0,
                        from_size: OpSize::I8,
                        to_size: OpSize::I32,
                        is_signed: false,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_movsx_without_rex_w_extends_to_i32() {
        let d = decode_one(b"\x0F\xBE\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts[1],
            Stmt::new(
                Some(1),
                Op::Extend(Extend {
                    value: 0,
                    from_size: OpSize::I8,
                    to_size: OpSize::I32,
                    is_signed: true,
                }),
            )
        );
        assert_eq!(
            d.stmts[2],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    value: 1,
                    size: OpSize::I32,
                }),
            )
        );
    }

    #[test]
    fn imul_uses_next_rip_including_escape_and_immediates() {
        for code in [
            &[0x48, 15, 0xaf, 5, 0xff, 0xff, 0xff, 0xff][..],
            &[0x6b, 5, 0xff, 0xff, 0xff, 0xff, 3],
            &[0x66, 0x69, 5, 0xff, 0xff, 0xff, 0xff, 2, 0],
            &[0x48, 0x69, 5, 0xff, 0xff, 0xff, 0xff, 4, 0, 0, 0],
        ] {
            let d = decode_one_at(code, 0, 0x4000).unwrap();
            assert_eq!(d.bytes_consumed, code.len());
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::Constant(Constant{value,size:OpSize::I64}) if value==0x4000+code.len() as u64-1)));
        }
    }

    #[test]
    fn decode_imul_r_rm_register_form() {
        let d = decode_one(b"\x48\x0F\xAF\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Mul,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_xadd_register_form_sets_flags_and_exchanges() {
        let d = decode_one(b"\x48\x0F\xC1\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::ArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::AluFlags(AluFlags {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn xadd_segment_is_an_address_input_for_memory_only() {
        for (p, seg) in [(0x64, SegmentReg::Fs), (0x65, SegmentReg::Gs)] {
            for opcode in [0xc0, 0xc1] {
                let bytes = [p, 0x48, 15, opcode, 2];
                for n in 0..bytes.len() {
                    assert!(matches!(
                        decode_one(&bytes[..n], 0),
                        Err(crate::DecodeError::Truncated)
                    ));
                }
                let d = decode_one(&bytes, 0).unwrap();
                assert_eq!(d.bytes_consumed, 5);
                assert_eq!(
                    d.stmts
                        .iter()
                        .filter(|s| matches!(&s.op, Op::LoadSegBase(x) if x.seg==seg))
                        .count(),
                    1
                );
                assert!(decode_one(&[p, 15, opcode, 0xc2], 0).is_err());
                assert!(decode_one(&[p, 0xf3, 15, opcode, 2], 0).is_err());
            }
        }
    }

    #[test]
    fn decode_xadd_memory_form_sets_flags_and_exchanges() {
        let d = decode_one(b"\x48\x0F\xC1\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadMem(_))));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::AluFlags(AluFlags {
                op: BinOpKind::Add,
                ..
            })
        )));
        let store_reg = d
            .stmts
            .iter()
            .position(|s| matches!(s.op, Op::StoreReg(StoreReg { reg: Gpr::Rcx, .. })))
            .unwrap();
        let store_mem = d
            .stmts
            .iter()
            .position(|s| matches!(s.op, Op::StoreMem(_)))
            .unwrap();
        let flags = d
            .stmts
            .iter()
            .position(|s| matches!(s.op, Op::AluFlags(_)))
            .unwrap();
        assert!(store_reg < flags);
        assert!(store_mem < flags);
    }

    #[test]
    fn decode_lock_xadd_memory_uses_atomic_ir() {
        let d = decode_one(b"\xF0\x48\x0F\xC1\x11", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::AtomicXadd(AtomicXadd {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(!d
            .stmts
            .iter()
            .any(|stmt| matches!(stmt.op, Op::StoreMem(_))));
        assert!(d
            .stmts
            .iter()
            .any(|stmt| matches!(stmt.op, Op::StoreReg(StoreReg { reg: Gpr::Rdx, .. }))));
        let atomic = d
            .stmts
            .iter()
            .position(|stmt| matches!(stmt.op, Op::AtomicXadd(_)))
            .unwrap();
        let store_reg = d
            .stmts
            .iter()
            .position(|stmt| matches!(stmt.op, Op::StoreReg(StoreReg { reg: Gpr::Rdx, .. })))
            .unwrap();
        let flags = d
            .stmts
            .iter()
            .position(|stmt| matches!(stmt.op, Op::AluFlags(_)))
            .unwrap();
        assert!(atomic < store_reg);
        assert!(store_reg < flags);
    }

    #[test]
    fn decode_movnti_stores_register_to_memory() {
        let d = decode_one(b"\x48\x0F\xC3\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 1,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let d = decode_one(b"\x0F\xC3\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreMem(StoreMem {
                size: OpSize::I32,
                ..
            })
        ));

        assert_eq!(
            decode_one(b"\x0F\xC3\xC8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC3))
        );
    }

    #[test]
    fn decode_imul_immediate_forms() {
        let imm8 = decode_one(b"\x48\x6B\xC1\xF0", 0).unwrap();
        assert_eq!(imm8.bytes_consumed, 4);
        assert_eq!(
            imm8.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0xFFFF_FFFF_FFFF_FFF0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Mul,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let imm32 = decode_one(b"\x48\x69\xC1\x34\x12\x00\x00", 0).unwrap();
        assert_eq!(imm32.bytes_consumed, 7);
        assert_eq!(
            imm32.stmts[1],
            Stmt::new(
                Some(1),
                Op::Constant(Constant {
                    value: 0x1234,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_movsx_mem_disp32_consumes_modrm_displacement() {
        let d = decode_one(b"\x48\x0F\xBE\x85\x78\x56\x34\x12", 0).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0x1234_5678,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::LoadMem(LoadMem {
                        addr: 2,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::Extend(Extend {
                        value: 3,
                        from_size: OpSize::I8,
                        to_size: OpSize::I64,
                        is_signed: true,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 4,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn movsxd_per_cpu_load_uses_the_end_of_the_prefixed_instruction() {
        let code = [0x65, 0x4c, 0x63, 0x35, 0x92, 0x23, 0xc3, 0x02];
        let pc = 0xffff_ffff_812f_ec9a;
        for i in 0..code.len() {
            assert_eq!(
                decode_one_at(&code[..i], 0, pc),
                Err(crate::DecodeError::Truncated)
            );
        }
        let d = decode_one_at(&code, 0, pc).unwrap();
        assert_eq!(d.bytes_consumed, code.len());
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::Constant(Constant {
                value: 0xffff_ffff_83f3_1034,
                ..
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadSegBase(LoadSegBase {
                seg: SegmentReg::Gs
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I32,
                ..
            })
        )));
        for code in [
            &[0x65, 0x48, 0x63, 0xc0][..],
            &[0x2e, 0x48, 0x63, 0],
            &[0x64, 0x67, 0x63, 0],
            &[0x65, 0xf0, 0x63, 0],
            &[0x64, 0xf3, 0x63, 0],
        ] {
            assert!(decode_one_at(code, 0, pc).is_err());
        }
    }

    #[test]
    fn decode_movsxd_relative_to_instruction_end_with_signed_displacement() {
        for (bytes, offset, pc, expected) in [
            (
                &b"\x48\x63\x0d\x6c\x4c\xde\x00"[..],
                0,
                0x1_4001_a685,
                0x1_40df_f2f8,
            ),
            (&b"\x90\x63\x05\xf8\xff\xff\xff"[..], 1, 0x2000, 0x1ffe),
        ] {
            let d = decode_one_at(bytes, offset, pc).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len() - offset);
            assert!(d.stmts.iter().any(|stmt| matches!(stmt.op,
                Op::Constant(Constant { value, size: OpSize::I64 }) if value == expected
            )));
            assert!(d.stmts.iter().any(|stmt| matches!(
                stmt.op,
                Op::LoadMem(LoadMem {
                    size: OpSize::I32,
                    ..
                })
            )));
        }
    }

    #[test]
    fn decode_movsxd_register_form_sign_extends_i32_to_i64() {
        let d = decode_one(b"\x48\x63\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Extend(Extend {
                        value: 0,
                        from_size: OpSize::I32,
                        to_size: OpSize::I64,
                        is_signed: true,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_movsxd_without_rex_w_copies_i32_destination() {
        let d = decode_one(b"\x63\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );

        let arpl = decode_one(b"\x66\x63\xC1", 0).unwrap();
        assert_eq!(arpl.bytes_consumed, 3);
        assert_eq!(
            arpl.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigill,
                }),
            )]
        );
    }

    #[test]
    fn decode_cmov_register_form_selects_between_source_and_old_dest() {
        let d = decode_one(b"\x48\x0F\x44\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Select(Select {
                        cc: CondCode::Eq,
                        true_value: 1,
                        false_value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn nop_sib_needs_the_entire_displacement() {
        let bytes = [15, 31, 132, 0, 0, 0, 0, 0];
        for n in 0..bytes.len() {
            assert_eq!(
                decode_one(&bytes[..n], 0),
                Err(crate::DecodeError::Truncated)
            );
        }
        assert_eq!(decode_one(&bytes, 0).unwrap().bytes_consumed, bytes.len());
    }

    #[test]
    fn cmov_rip_relative_uses_next_pc_before_select() {
        let d = decode_one_at(&[0x48, 0x0f, 0x44, 5, 0x30, 0xa7, 2, 0], 0, 0x00d8_48d8).unwrap();
        assert_eq!(d.bytes_consumed, 8);
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(&s.op, Op::Constant(c) if c.value==0x00da_f010)));
    }

    #[test]
    fn decode_cmov_memory_form_uses_operand_size() {
        let d = decode_one(b"\x66\x0F\x45\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I16,
                ..
            })
        )));
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Select(Select {
                cc: CondCode::Ne,
                size: OpSize::I16,
                ..
            })
        )));
    }

    #[test]
    fn decode_setcc_register_form_stores_selected_byte() {
        let d = decode_one(b"\x0F\x94\xC0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Select(Select {
                        cc: CondCode::Eq,
                        true_value: 0,
                        false_value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_setcc_memory_form_stores_selected_byte() {
        let d = decode_one(b"\x0F\x95\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Select(Select {
                cc: CondCode::Ne,
                size: OpSize::I8,
                ..
            })
        )));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreMem(StoreMem {
                size: OpSize::I8,
                ..
            })
        ));
    }

    #[test]
    fn decode_parity_setcc_memory_reads_pf_without_updating_flags() {
        for (op, expected) in [(0x9a, CondCode::Ne), (0x9b, CondCode::Eq)] {
            let d = decode_one(&[15, op, 3], 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert!(matches!(d.stmts[0].op, Op::LoadRflags(_)));
            assert!(matches!(
                d.stmts[1].op,
                Op::Constant(Constant { value: 4, .. })
            ));
            assert!(d
                .stmts
                .iter()
                .any(|s| matches!(s.op,Op::Select(Select{cc,..}) if cc==expected)));
            assert!(matches!(
                d.stmts.last().unwrap().op,
                Op::StoreMem(StoreMem {
                    size: OpSize::I8,
                    ..
                })
            ));
            assert!(!d
                .stmts
                .iter()
                .any(|s| matches!(s.op, Op::StoreRflagsFromNzcv(_))));
        }
    }

    #[test]
    fn decode_setcc_rip_relative_uses_next_instruction_pc() {
        let d = decode_one_at(b"\x0F\x95\x05\x7D\x4C\xDB\x00", 0, 0x1_4004_A623).unwrap();
        assert_eq!(d.bytes_consumed, 7);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Constant(Constant {
                value: 0x1_40DF_F2A7,
                size: OpSize::I64,
            })
        )));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreMem(StoreMem {
                size: OpSize::I8,
                ..
            })
        ));
    }

    #[test]
    fn decode_popcnt_requires_f3_prefix() {
        let r = decode_one(b"\x48\x0F\xB8\xC1", 0);
        assert_eq!(r.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0xB8));
    }

    #[test]
    fn decode_popcnt_with_f3_prefix() {
        let d = decode_one(b"\xF3\x48\x0F\xB8\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Popcnt(Popcnt {
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::WriteFlagsPopcnt(prisma_ir::WriteFlagsPopcnt {
                        src: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::Constant(Constant {
                        value: 0,
                        size: OpSize::I64
                    })
                ),
                Stmt::new(
                    None,
                    Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv {
                        carry: RflagsCarryMode::Clear,
                        pf: Some(4),
                        af: Some(4),
                    })
                ),
            ]
        );
    }

    #[test]
    fn decode_lzcnt_tzcnt_write_exact_count_zero_flags() {
        let lzcnt = decode_one(b"\xF3\x48\x0F\xBD\xC1", 0).unwrap();
        assert_eq!(lzcnt.bytes_consumed, 5);
        assert_rflags_publish(&lzcnt.stmts, RflagsCarryMode::ArmCarry);
        assert!(matches!(lzcnt.stmts[1].op, Op::Lzcnt(_)));
        assert_eq!(
            &lzcnt.stmts[3],
            &Stmt::new(
                None,
                Op::WriteFlagsCountZero(prisma_ir::WriteFlagsCountZero {
                    src: 0,
                    result: 1,
                    size: OpSize::I64,
                }),
            )
        );

        let tzcnt = decode_one(b"\xF3\x48\x0F\xBC\xC1", 0).unwrap();
        assert_eq!(tzcnt.bytes_consumed, 5);
        assert_rflags_publish(&tzcnt.stmts, RflagsCarryMode::ArmCarry);
        assert!(matches!(tzcnt.stmts[1].op, Op::Tzcnt(_)));
        assert_eq!(
            &tzcnt.stmts[3],
            &Stmt::new(
                None,
                Op::WriteFlagsCountZero(prisma_ir::WriteFlagsCountZero {
                    src: 0,
                    result: 1,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_bsf_bare_is_tzcnt_with_zero_select() {
        // bsf rax, rcx  (48 0F BC C1) — bare (no F3) => BSF, not TZCNT.
        let d = decode_one(b"\x48\x0F\xBC\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        // src load, old-dst load, tzcnt, zero const, cmpflags, select, store,
        // persistent ZF publication.
        assert_eq!(
            d.stmts[0],
            Stmt::new(
                Some(0),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rcx,
                    size: OpSize::I64,
                }),
            )
        );
        assert!(matches!(d.stmts[2].op, Op::Tzcnt(Tzcnt { value: 0, .. })));
        assert!(matches!(
            d.stmts.iter().find_map(|s| match &s.op {
                Op::Select(sel) => Some(sel.cc),
                _ => None,
            }),
            Some(CondCode::Eq)
        ));
        assert!(matches!(
            d.stmts[d.stmts.len() - 2].op,
            Op::StoreReg(StoreReg { reg: Gpr::Rax, .. })
        ));
        assert_eq!(
            d.stmts.last().unwrap(),
            &Stmt::new(
                None,
                Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv {
                    carry: RflagsCarryMode::Preserve,
                    pf: None,
                    af: None,
                }),
            )
        );
    }

    #[test]
    fn decode_bsr_bare_is_width_minus_lzcnt() {
        // bsr rax, rcx  (48 0F BD C1) — bare => BSR = (width-1) - lzcnt.
        let d = decode_one(b"\x48\x0F\xBD\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(matches!(d.stmts[2].op, Op::Lzcnt(Lzcnt { value: 0, .. })));
        assert_eq!(
            d.stmts[3],
            Stmt::new(
                Some(3),
                Op::Constant(Constant {
                    value: 63,
                    size: OpSize::I64,
                }),
            )
        );
        assert_eq!(
            d.stmts[4],
            Stmt::new(
                Some(4),
                Op::BinOp(BinOp {
                    op: BinOpKind::Sub,
                    lhs: 3,
                    rhs: 2,
                    size: OpSize::I64,
                }),
            )
        );
    }

    #[test]
    fn decode_bsf_bsr_memory_forms() {
        let bsf = decode_one(b"\x48\x0F\xBC\x01", 0).unwrap();
        assert_eq!(bsf.bytes_consumed, 4);
        assert!(bsf.stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadMem(LoadMem {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(bsf.stmts.iter().any(|s| matches!(
            s.op,
            Op::Tzcnt(Tzcnt {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(matches!(
            bsf.stmts[bsf.stmts.len() - 2].op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
                ..
            })
        ));
        assert!(matches!(
            bsf.stmts.last().unwrap().op,
            Op::StoreRflagsFromNzcv(StoreRflagsFromNzcv {
                carry: RflagsCarryMode::Preserve,
                pf: None,
                af: None,
            })
        ));

        let bsr = decode_one(b"\x48\x0F\xBD\x01", 0).unwrap();
        assert_eq!(bsr.bytes_consumed, 4);
        assert!(bsr.stmts.iter().any(|s| matches!(
            s.op,
            Op::Lzcnt(Lzcnt {
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn decode_bswap_registers() {
        let d = decode_one(b"\x48\x0F\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Bswap(Bswap {
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );

        let d = decode_one(b"\x41\x0F\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::R8,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Bswap(Bswap {
                        value: 0,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::R8,
                        value: 1,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_bswap_rejects_16_bit_operand_size() {
        let r = decode_one(b"\x66\x0F\xC8", 0);
        assert_eq!(r.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0xC8));
    }

    #[test]
    fn decode_cmpxchg_rm_r_register_direct_emission_order() {
        // cmpxchg rcx, rdx  (REX.W 0F B1 /r, modrm 0xD1 = 11 010 001):
        //   reg=rdx (src), rm=rcx (dst). I64 operands.
        let d = decode_one(b"\x48\x0F\xB1\xD1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                // ref_acc = RAX (operand size)
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                // ref_rax_full = RAX (I64) for the accumulator writeback width
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                // ref_src = ModRM.reg (rdx)
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdx,
                        size: OpSize::I64,
                    }),
                ),
                // ref_dst = ModRM.rm (rcx)
                Stmt::new(
                    Some(3),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                // ZF = (acc == dst); result ref required by the Rust lowerer.
                Stmt::new(
                    Some(4),
                    Op::CmpFlags(CmpFlags {
                        lhs: 0,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                // new_dst: equal -> src, else dst unchanged.
                Stmt::new(
                    Some(5),
                    Op::Select(Select {
                        cc: CondCode::Eq,
                        true_value: 2,
                        false_value: 3,
                        size: OpSize::I64,
                    }),
                ),
                // new_rax: equal -> full RAX (unchanged), else dst (failure).
                Stmt::new(
                    Some(6),
                    Op::Select(Select {
                        cc: CondCode::Eq,
                        true_value: 1,
                        false_value: 3,
                        size: OpSize::I64,
                    }),
                ),
                // Accumulator writeback FIRST.
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 6,
                        size: OpSize::I64,
                    }),
                ),
                // Then DEST.
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 5,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_cmpxchg_rm8_r8_byte_forms() {
        let reg = decode_one(b"\x0F\xB0\xD1", 0).unwrap();
        assert_eq!(reg.bytes_consumed, 3);
        assert_rflags_publish(&reg.stmts, RflagsCarryMode::InvertArmCarry);
        let reg_without_publish = without_rflags_publish(&reg.stmts);
        assert_eq!(
            reg_without_publish[0],
            Stmt::new(
                Some(0),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rax,
                    size: OpSize::I8,
                }),
            )
        );
        assert!(reg.stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I8,
                ..
            })
        )));
        assert!(matches!(
            reg_without_publish.last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rcx,
                size: OpSize::I8,
                ..
            })
        ));

        let mem = decode_one(b"\x0F\xB0\x11", 0).unwrap();
        assert_eq!(mem.bytes_consumed, 3);
        assert_rflags_publish(&mem.stmts, RflagsCarryMode::InvertArmCarry);
        let mem_without_publish = without_rflags_publish(&mem.stmts);
        assert!(mem.stmts.iter().any(|s| matches!(
            s.op,
            Op::AtomicCmpxchg(AtomicCmpxchg {
                size: OpSize::I8,
                ..
            })
        )));
        assert!(!mem_without_publish
            .iter()
            .any(|s| matches!(s.op, Op::LoadMem(_) | Op::StoreMem(_))));
        assert!(mem_without_publish.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I8,
                ..
            })
        )));
    }

    #[test]
    fn decode_cmpxchg_prefix_guards_reject() {
        // F3 without LOCK is invalid for 0F B1 (mirrors the C++ guard).
        assert_eq!(
            decode_one(b"\xF3\x0F\xB1\xD1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xB1))
        );
        // REX.W combined with the 0x66 operand-size override is invalid.
        assert_eq!(
            decode_one(b"\x66\x48\x0F\xB1\xD1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xB1))
        );
        // LOCK is valid for memory destinations now that the IR can model CAS.
        assert!(decode_one(b"\xF0\x0F\xB1\x11", 0).is_ok());
        // LOCK remains invalid for register destinations.
        assert_eq!(
            decode_one(b"\xF0\x0F\xB1\xD1", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xB1))
        );
    }

    #[test]
    fn decode_cmpxchg_i16_failure_writes_ax_only() {
        // cmpxchg cx, dx  (66 0F B1 /r, modrm 0xD1): I16 operands. The failure
        // writeback selects into AX (I16), preserving the rest of RAX.
        let d = decode_one(b"\x66\x0F\xB1\xD1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        let stmts = without_rflags_publish(&d.stmts);
        // No ref_rax_full load for I16: acc, src, dst, cmp, new_dst, new_rax.
        assert_eq!(stmts.len(), 8);
        assert_eq!(
            stmts[0],
            Stmt::new(
                Some(0),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rax,
                    size: OpSize::I16,
                }),
            )
        );
        // ref_src is ref 1 (no full-RAX load was inserted).
        assert_eq!(
            stmts[1],
            Stmt::new(
                Some(1),
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rdx,
                    size: OpSize::I16,
                }),
            )
        );
        // new_rax selects acc (success keeps AX) vs dst (failure), at I16.
        assert_eq!(
            stmts[5],
            Stmt::new(
                Some(5),
                Op::Select(Select {
                    cc: CondCode::Eq,
                    true_value: 0,
                    false_value: 2,
                    size: OpSize::I16,
                }),
            )
        );
        // Accumulator store is I16 (AX only) and comes before the DEST store.
        assert_eq!(
            stmts[6],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    value: 5,
                    size: OpSize::I16,
                }),
            )
        );
        assert!(matches!(
            stmts[7].op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rcx,
                size: OpSize::I16,
                ..
            })
        ));
    }

    #[test]
    fn decode_cmpxchg_memory_form_compares_and_stores() {
        // cmpxchg [rcx], rdx  (0F B1 /r, modrm 0x11 = 00 010 001): mod != 3.
        let d = decode_one(b"\x48\x0F\xB1\x11", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        let stmts = without_rflags_publish(&d.stmts);
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::AtomicCmpxchg(AtomicCmpxchg {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(!stmts
            .iter()
            .any(|s| matches!(s.op, Op::LoadMem(_) | Op::StoreMem(_))));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::CmpFlags(CmpFlags {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn decode_cmpxchg8b_memory_form_uses_atomic_i64_cas() {
        // cmpxchg8b [rax]: 0F C7 /1, ModRM 08 = 00 001 000.
        let d = decode_one(b"\x0F\xC7\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::Preserve);
        let stmts = without_rflags_publish(&d.stmts);

        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::AtomicCmpxchg(AtomicCmpxchg {
                size: OpSize::I64,
                ..
            })
        )));
        assert!(!stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadMem(_) | Op::StoreMem(_) | Op::LoadMemTSO(_) | Op::StoreMemTSO(_)
        )));
        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::CmpFlags(CmpFlags {
                size: OpSize::I64,
                ..
            })
        )));
        assert_eq!(
            stmts
                .iter()
                .filter(|s| matches!(
                    s.op,
                    Op::Select(Select {
                        cc: CondCode::Eq,
                        ..
                    })
                ))
                .count(),
            2
        );
        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
                ..
            })
        )));
        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rdx,
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn decode_cmpxchg16b_memory_form_uses_atomic_pair_cas() {
        // cmpxchg16b [rax]: REX.W 0F C7 /1, ModRM 08 = 00 001 000.
        let d = decode_one(b"\x48\x0F\xC7\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::Preserve);
        let stmts = without_rflags_publish(&d.stmts);

        let pair_stmt = stmts
            .iter()
            .find(|stmt| matches!(stmt.op, Op::AtomicCmpxchgPair(_)))
            .expect("pair CAS IR");
        let old_low = pair_stmt.result.expect("pair CAS low result");
        let old_high = match &pair_stmt.op {
            Op::AtomicCmpxchgPair(pair) => pair.old_high,
            _ => unreachable!(),
        };
        assert_ne!(old_low, old_high, "pair CAS results need distinct refs");

        let mut defined_refs = stmts
            .iter()
            .filter_map(|stmt| stmt.result)
            .chain([old_high])
            .collect::<Vec<_>>();
        let definition_count = defined_refs.len();
        defined_refs.sort_unstable();
        defined_refs.dedup();
        assert_eq!(
            defined_refs.len(),
            definition_count,
            "every decoded output needs a unique IR ref"
        );
        assert!(!stmts.iter().any(|s| matches!(
            s.op,
            Op::LoadMem(_) | Op::StoreMem(_) | Op::LoadMemTSO(_) | Op::StoreMemTSO(_)
        )));
        assert_eq!(
            stmts
                .iter()
                .filter(|s| matches!(
                    s.op,
                    Op::Compare(Compare {
                        cc: CondCode::Eq,
                        size: OpSize::I64,
                        ..
                    })
                ))
                .count(),
            2
        );
        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::CmpFlags(CmpFlags {
                size: OpSize::I64,
                ..
            })
        )));
        assert_eq!(
            stmts
                .iter()
                .filter(|s| matches!(
                    s.op,
                    Op::Select(Select {
                        cc: CondCode::Eq,
                        size: OpSize::I64,
                        ..
                    })
                ))
                .count(),
            2
        );
        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
                ..
            })
        )));
        assert!(stmts.iter().any(|s| matches!(
            s.op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rdx,
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn decode_cmpxchg8b16b_rejects_invalid_forms() {
        // /0 is not CMPXCHG8B/CMPXCHG16B.
        assert_eq!(
            decode_one(b"\x0F\xC7\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC7))
        );
        // Register-direct /1 is invalid.
        assert_eq!(
            decode_one(b"\x0F\xC7\xC8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC7))
        );
    }

    #[test]
    fn decode_crc32c_register_forms() {
        let d = decode_one(b"\xF2\x0F\x38\xF0\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Crc32c(prisma_ir::Crc32c {
                        crc: 0,
                        data: 1,
                        data_size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );

        let d = decode_one(b"\xF2\x48\x0F\x38\xF1\xC1", 0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Crc32c(prisma_ir::Crc32c {
                        crc: 0,
                        data: 1,
                        data_size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_movbe_memory_forms() {
        let d = decode_one(b"\x0F\x38\xF0\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Bswap(Bswap {
                size: OpSize::I32,
                ..
            })
        )));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rcx,
                size: OpSize::I32,
                ..
            })
        ));

        let d = decode_one(b"\x66\x0F\x38\xF1\x08", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert!(d.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::Bswap(Bswap {
                size: OpSize::I16,
                ..
            })
        )));
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreMem(StoreMem {
                size: OpSize::I16,
                ..
            })
        ));
    }

    #[test]
    fn decode_movbe_rejects_register_rm_form() {
        let r = decode_one(b"\x0F\x38\xF0\xC1", 0);
        assert_eq!(r.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0xF0));
    }

    #[test]
    fn decode_crc32c_requires_f2_prefix() {
        let r = decode_one(b"\x0F\x38\xF1\xC1", 0);
        assert_eq!(r.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0xF1));
    }

    #[test]
    fn decode_cond_jump_rel8() {
        let d = decode_one_at(b"\x74\xFE", 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::CondJumpRel(CondJumpRel {
                    cc: CondCode::Eq,
                    target_guest_pc: 0x1000,
                    fallthrough_guest_pc: 0x1002,
                }),
            )]
        );
    }

    #[test]
    fn decode_cond_jump_rel8_covers_supported_conditions() {
        let supported: &[(u8, CondCode)] = &[
            (0x70, CondCode::Ov),
            (0x71, CondCode::NoOv),
            (0x74, CondCode::Eq),
            (0x75, CondCode::Ne),
            (0x76, CondCode::Ule),
            (0x77, CondCode::Ugt),
            (0x78, CondCode::Mi),
            (0x79, CondCode::Pl),
            (0x7C, CondCode::Slt),
            (0x7D, CondCode::Sge),
            (0x7E, CondCode::Sle),
            (0x7F, CondCode::Sgt),
        ];

        for &(opcode, cc) in supported {
            let d = decode_one_at(&[opcode, 0x02], 0, 0x1000).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::CondJumpRel(CondJumpRel {
                        cc,
                        target_guest_pc: 0x1004,
                        fallthrough_guest_pc: 0x1002,
                    }),
                )]
            );
        }
    }

    #[test]
    fn decode_cond_jump_rel8_requires_no_rex_and_no_operand_override() {
        let d = decode_one(b"\x48\x74\x00", 0);
        assert_eq!(d.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0x74));
        let d = decode_one(b"\x66\x74\x00", 0);
        assert_eq!(d.unwrap_err(), crate::DecodeError::UnsupportedOpcode(0x74));
    }

    #[test]
    fn decode_cond_jump_rel8_reads_persistent_parity_flag() {
        for (opcode, expected_cc) in [(0x7A, CondCode::Ne), (0x7B, CondCode::Eq)] {
            let d = decode_one(&[opcode, 0], 0).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert!(matches!(
                d.stmts.first(),
                Some(Stmt {
                    op: Op::LoadRflags(_),
                    ..
                })
            ));
            assert!(matches!(
                d.stmts.last(),
                Some(Stmt {
                    op: Op::CondJumpRel(CondJumpRel { cc, .. }),
                    ..
                }) if *cc == expected_cc
            ));
        }
    }

    #[test]
    fn decode_cond_jump_rel8_reads_persistent_carry_flag() {
        for (opcode, expected_cc) in [(0x72, CondCode::Ne), (0x73, CondCode::Eq)] {
            let d = decode_one(&[opcode, 0], 0).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert!(matches!(
                d.stmts.first(),
                Some(Stmt {
                    op: Op::LoadRflags(_),
                    ..
                })
            ));
            assert!(matches!(
                d.stmts.last(),
                Some(Stmt {
                    op: Op::CondJumpRel(CondJumpRel { cc, .. }),
                    ..
                }) if *cc == expected_cc
            ));
        }
    }

    #[test]
    fn decode_jnp_rel32_reads_persistent_parity_flag() {
        let d = decode_one_at(b"\x0F\x8B\x2C\x01\x00\x00", 0, 0x1_4006_24c6).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                op: Op::LoadRflags(_),
                ..
            })
        ));
        assert!(matches!(
            d.stmts.last(),
            Some(Stmt {
                op: Op::CondJumpRel(CondJumpRel {
                    cc: CondCode::Eq,
                    target_guest_pc: 0x1_4006_25f8,
                    fallthrough_guest_pc: 0x1_4006_24cc,
                }),
                ..
            })
        ));
    }

    #[test]
    fn decode_jb_rel32_reads_persistent_carry_flag() {
        let d = decode_one_at(b"\x0F\x82\x6B\x00\x00\x00", 0, 0x1_4005_0a58).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert!(matches!(
            d.stmts.first(),
            Some(Stmt {
                op: Op::LoadRflags(_),
                ..
            })
        ));
        assert!(matches!(
            d.stmts.last(),
            Some(Stmt {
                op: Op::CondJumpRel(CondJumpRel {
                    cc: CondCode::Ne,
                    target_guest_pc: 0x1_4005_0ac9,
                    fallthrough_guest_pc: 0x1_4005_0a5e,
                }),
                ..
            })
        ));
    }

    #[test]
    fn decode_cond_jump_rel32() {
        // 0F 80 F0 FF FF FF => je rel32(-16) with 0x2000 PC
        let d = decode_one_at(b"\x0F\x80\xF0\xFF\xFF\xFF", 0, 0x2000).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::CondJumpRel(CondJumpRel {
                    cc: CondCode::Ov,
                    target_guest_pc: 0x1FF6,
                    fallthrough_guest_pc: 0x2006,
                }),
            )]
        );
    }

    #[test]
    fn decode_call_rel32() {
        let d = decode_one_at(b"\xE8\xFE\xFF\xFF\xFF", 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::CallRel(CallRel {
                    target_guest_pc: 0x1003,
                    return_guest_pc: 0x1005,
                }),
            )]
        );
    }

    #[test]
    fn decode_cond_jump_rel32_covers_supported_conditions() {
        let supported: &[(u8, CondCode)] = &[
            (0x80, CondCode::Ov),
            (0x81, CondCode::NoOv),
            (0x84, CondCode::Eq),
            (0x85, CondCode::Ne),
            (0x86, CondCode::Ule),
            (0x87, CondCode::Ugt),
            (0x88, CondCode::Mi),
            (0x89, CondCode::Pl),
            (0x8C, CondCode::Slt),
            (0x8D, CondCode::Sge),
            (0x8E, CondCode::Sle),
            (0x8F, CondCode::Sgt),
        ];

        for &(opcode, cc) in supported {
            let d = decode_one_at(&[0x0F, opcode, 0x02, 0x00, 0x00, 0x00], 0, 0x1000).unwrap();
            assert_eq!(d.bytes_consumed, 6);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::CondJumpRel(CondJumpRel {
                        cc,
                        target_guest_pc: 0x1008,
                        fallthrough_guest_pc: 0x1006,
                    }),
                )]
            );
        }
    }

    #[test]
    fn decode_call_rel32_rejects_prefixes() {
        assert_eq!(
            decode_one(b"\x66\xE8\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xE8))
        );
        assert_eq!(
            decode_one(b"\x2E\xE8\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xE8))
        );
        assert_eq!(
            decode_one(b"\x48\xE8\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xE8))
        );
    }

    #[test]
    fn decode_call_rel32_truncates_when_missing_imm() {
        assert_eq!(decode_one(b"\xE8", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xE8\x01", 0),
            Err(crate::DecodeError::Truncated)
        );
    }

    #[test]
    fn decode_jump_rel8() {
        let d = decode_one_at(b"\xEB\xFE", 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::JumpRel(JumpRel {
                    target_guest_pc: 0x1000,
                }),
            )]
        );
    }

    #[test]
    fn decode_jrcxz_rel8() {
        let d = decode_one_at(b"\xE3\x02", 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::CmpFlags(CmpFlags {
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::CondJumpRel(CondJumpRel {
                        cc: CondCode::Eq,
                        target_guest_pc: 0x1004,
                        fallthrough_guest_pc: 0x1002,
                    }),
                ),
            ]
        );

        let d = decode_one_at(b"\x67\xE3\xFE", 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts[0].op,
            Op::LoadReg(LoadReg {
                reg: Gpr::Rcx,
                size: OpSize::I32,
            })
        ));
    }

    #[test]
    fn decode_loop_rel8_decrements_counter_and_branches_on_nonzero() {
        let d = decode_one_at(b"\xE2\xFE", 0, 0x9000).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rcx,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::Constant(Constant {
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::CmpFlags(CmpFlags {
                        lhs: 2,
                        rhs: 4,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::CondJumpRel(CondJumpRel {
                        cc: CondCode::Ne,
                        target_guest_pc: 0x9000,
                        fallthrough_guest_pc: 0x9002,
                    }),
                ),
            ]
        );

        let d = decode_one_at(b"\x67\xE2\x00", 0, 0x9000).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts[0].op,
            Op::LoadReg(LoadReg {
                reg: Gpr::Rcx,
                size: OpSize::I32,
            })
        ));
    }

    #[test]
    fn decode_jump_rel32() {
        let d = decode_one_at(b"\xE9\xFC\xFF\xFF\xFF", 0, 0x2000).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::JumpRel(JumpRel {
                    target_guest_pc: 0x2001,
                }),
            )]
        );
    }

    #[test]
    fn decode_jump_rel32_truncates_when_missing_imm() {
        assert_eq!(decode_one(b"\xE9", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xE9\x01\x00\x00", 0),
            Err(crate::DecodeError::Truncated)
        );
    }

    #[test]
    fn decode_jump_relative_rejects_prefixes() {
        assert_eq!(
            decode_one(b"\x66\xEB\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xEB))
        );
        assert_eq!(
            decode_one(b"\x2E\xEB\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xEB))
        );
        assert_eq!(
            decode_one(b"\x48\xEB\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xEB))
        );
        assert_eq!(
            decode_one(b"\x66\xE9\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xE9))
        );
        assert_eq!(
            decode_one(b"\x2E\xE9\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xE9))
        );
        assert_eq!(
            decode_one(b"\x48\xE9\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xE9))
        );
    }

    #[test]
    fn decode_ret_ops() {
        let d = decode_one(b"\xC3", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(d.stmts, vec![Stmt::new(None, Op::Return(Return))]);

        let d = decode_one_at(b"\xC2\x34\x12", 0, 0x1000).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::RetAdjusted(RetAdjusted { pop_bytes: 0x123c }),
            )]
        );
    }

    #[test]
    fn decode_leave() {
        let d = decode_one(b"\xC9", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rsp,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::LoadMem(LoadMem {
                        addr: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rbp,
                        value: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: 8 })),
            ]
        );
    }

    #[test]
    fn decode_enter_level_zero_sets_up_stack_frame() {
        let d = decode_one(b"\xC8\x20\x00\x00", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: -8 })),
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 2,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rbp,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: -0x20 })),
            ]
        );

        assert_eq!(
            decode_one(b"\xC8\x20\x00", 0),
            Err(crate::DecodeError::Truncated)
        );
        assert_eq!(
            decode_one(b"\xC8\x20\x00\x01", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC8))
        );
    }

    #[test]
    fn decode_ret_imm16_truncates_when_missing_imm() {
        assert_eq!(decode_one(b"\xC2", 0), Err(crate::DecodeError::Truncated));
        assert_eq!(
            decode_one(b"\xC2\x12", 0),
            Err(crate::DecodeError::Truncated)
        );
    }

    #[test]
    fn decode_ret_rejects_prefixes() {
        assert_eq!(
            decode_one(b"\x66\xC3", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC3))
        );
        assert_eq!(
            decode_one(b"\x2E\xC2\x34\x12", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC2))
        );
        assert_eq!(
            decode_one(b"\xF0\xC2\x34\x12", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC2))
        );
        assert_eq!(
            decode_one(b"\x66\xC2\x34\x12", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC2))
        );
        assert_eq!(
            decode_one(b"\xF0\xC3", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC3))
        );
        assert_eq!(
            decode_one(b"\x2E\xC3", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xC3))
        );
    }

    #[test]
    fn decode_iret_emits_sigill_trap() {
        let d = decode_one(b"\xCF", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigill,
                }),
            )]
        );

        assert_eq!(
            decode_one(b"\x66\xCF", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xCF))
        );
    }

    #[test]
    fn decode_control_and_debug_register_moves_emit_sigill_traps() {
        for bytes in [
            b"\x0F\x20\xC0".as_slice(),
            b"\x0F\x21\xC0".as_slice(),
            b"\x0F\x22\xC0".as_slice(),
            b"\x0F\x23\xC0".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\x0F\x20\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x20))
        );
        assert_eq!(
            decode_one(b"\x66\x0F\x22\xC0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x22))
        );
    }

    #[test]
    fn decode_vmx_and_smx_privileged_instructions_emit_sigill_traps() {
        let getsec = decode_one(b"\x0F\x37", 0).unwrap();
        assert_eq!(getsec.bytes_consumed, 2);
        assert_eq!(
            getsec.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigill,
                }),
            )]
        );

        for (bytes, consumed) in [
            (b"\x0F\x78\xC0".as_slice(), 3),
            (b"\x0F\x79\xC0".as_slice(), 3),
            (b"\x0F\x78\x40\x10".as_slice(), 4),
            (b"\x0F\x79\x84\x88\x20\x00\x00\x00".as_slice(), 8),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, consumed);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\x66\x0F\x78\xC0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x78))
        );
    }

    #[test]
    fn decode_ud1_ud0_emit_sigill_and_consume_modrm_operands() {
        for (bytes, consumed) in [
            (b"\x0F\xB9\xC0".as_slice(), 3),
            (b"\x0F\xB9\x40\x10".as_slice(), 4),
            (b"\x0F\xFF\xC0".as_slice(), 3),
            (b"\x0F\xFF\x84\x88\x20\x00\x00\x00".as_slice(), 8),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, consumed);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\x66\x0F\xB9\xC0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xB9))
        );
    }

    #[test]
    fn decode_group3_not_neg() {
        let d = decode_one(b"\xF7\xD0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0xFFFF_FFFF,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Xor,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I32,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I32,
                    }),
                ),
            ]
        );

        let d = decode_one(b"\x48\xF7\x18\x10", 0).unwrap();
        assert!(d.bytes_consumed >= 2);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert!(matches!(
            without_flag_side_effects(&d.stmts).last().unwrap().op,
            Op::StoreMem(_)
        ));

        let d = decode_one(b"\xF7\x18\x10", 0).unwrap();
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert!(matches!(
            without_flag_side_effects(&d.stmts).last().unwrap().op,
            Op::StoreMem(_)
        ));
    }

    #[test]
    fn decode_test_rm_r_sets_alu_flags_without_result_store() {
        let d = decode_one(b"\x48\x85\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::Clear);
        let nzcv_write = d
            .stmts
            .iter()
            .position(|stmt| matches!(stmt.op, Op::AluFlags(_)))
            .unwrap();
        assert_eq!(nzcv_write, 3, "NZCV must be written before the PF graph");
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::AluFlags(AluFlags {
                        op: BinOpKind::And,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_test_rm8_r8_sets_alu_flags_without_result_store() {
        let d = decode_one(b"\x84\xC8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::Clear);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::AluFlags(AluFlags {
                        op: BinOpKind::And,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn group3_rip_relative_includes_prefix_and_trailing_immediate() {
        for bytes in [
            &[0xf6, 0x05, 0xfc, 0xff, 0xff, 0xff, 2][..],
            &[0x66, 0xf7, 0x05, 0xfc, 0xff, 0xff, 0xff, 1, 0],
            &[0x48, 0xf7, 0x05, 0xfc, 0xff, 0xff, 0xff, 1, 0, 0, 0],
            &[0x48, 0xf7, 0x15, 0xfc, 0xff, 0xff, 0xff],
            &[0xf7, 0x1d, 0xfc, 0xff, 0xff, 0xff],
            &[0xf7, 0x25, 0xfc, 0xff, 0xff, 0xff],
        ] {
            let d = decode_one_at(bytes, 0, 0x4000).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            let address = d
                .stmts
                .iter()
                .find_map(|s| match &s.op {
                    Op::LoadMem(mem) => Some(mem.addr),
                    _ => None,
                })
                .unwrap();
            assert!(d.stmts.iter().any(|s| s.result == Some(address)
                && matches!(&s.op,Op::Constant(c) if c.value==0x4000+bytes.len() as u64-4)));
        }
    }

    #[test]
    fn decode_group3_test_immediate_sets_alu_flags() {
        let d = decode_one(b"\xF6\xC0\x80", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert_rflags_publish(&d.stmts, RflagsCarryMode::Clear);
        assert_eq!(
            without_rflags_publish(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x80,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::AluFlags(AluFlags {
                        op: BinOpKind::And,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group3_neg() {
        let d = decode_one(b"\xF7\xD8", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts[2],
            Stmt::new(
                Some(2),
                Op::BinOp(BinOp {
                    op: BinOpKind::Sub,
                    lhs: 1,
                    rhs: 0,
                    size: OpSize::I32,
                }),
            )
        );
    }

    #[test]
    fn decode_group3_not_byte() {
        // F6 /2: NOT r/m8 -> dst = dst XOR 0xFF
        let d = decode_one(b"\xF6\xD3", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rbx,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0xFF,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Xor,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rbx,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group3_neg_byte() {
        // F6 /3: NEG r/m8 -> dst = 0 - dst
        let d = decode_one(b"\xF6\xD8", 0).unwrap();
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            without_flag_side_effects(&d.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn rip_byte_update_uses_busybox_next_ip() {
        for (code, expected) in [
            (&[0xfe, 0x05, 0xaf, 0xab, 7, 0][..], 0x55c9_9834_1a46),
            (
                &[0x40, 0xfe, 0x0d, 0xf0, 0xff, 0xff, 0xff],
                0x55c9_982c_6e88,
            ),
            (&[0xfe, 0x04, 0x25, 0xaf, 0xab, 7, 0], 0x7abaf),
        ] {
            let d = decode_one_at(code, 0, 0x55c9_982c_6e91).unwrap();
            assert_eq!(d.bytes_consumed, code.len());
            assert!(matches!(&d.stmts[1].op,Op::Constant(c) if c.value==expected));
            assert!(matches!(&d.stmts[2].op,Op::LoadMem(m) if m.addr==1));
            assert!(matches!(&d.stmts[4].op,Op::StoreMem(m) if m.addr==1));
        }
    }

    #[test]
    fn decode_group4_inc_dec_byte_memory() {
        // FE /0: INC byte ptr [rax]
        let inc = decode_one(b"\xFE\x00", 0).unwrap();
        assert!(inc.bytes_consumed >= 2);
        let inc_destination_index = inc
            .stmts
            .iter()
            .position(|stmt| {
                matches!(
                    &stmt.op,
                    Op::StoreMem(StoreMem {
                        size: OpSize::I8,
                        ..
                    })
                )
            })
            .expect("INC must publish its memory destination");
        let inc_rflags_index = inc
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("INC must publish RFLAGS");
        assert!(inc_destination_index < inc_rflags_index);
        assert!(inc.stmts.iter().any(|s| matches!(
            s.op,
            Op::BinOp(BinOp {
                op: BinOpKind::Add,
                size: OpSize::I8,
                ..
            })
        )));
        assert!(inc.stmts.iter().any(|s| matches!(
            s.op,
            Op::AluFlagsPreserveCarry(AluFlagsPreserveCarry {
                op: BinOpKind::Add,
                size: OpSize::I8,
                ..
            })
        )));

        // FE /1: DEC byte ptr [rax]
        let dec = decode_one(b"\xFE\x08", 0).unwrap();
        assert!(dec.bytes_consumed >= 2);
        let dec_destination_index = dec
            .stmts
            .iter()
            .position(|stmt| {
                matches!(
                    &stmt.op,
                    Op::StoreMem(StoreMem {
                        size: OpSize::I8,
                        ..
                    })
                )
            })
            .expect("DEC must publish its memory destination");
        let dec_rflags_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("DEC must publish RFLAGS");
        let dec_nzcv_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::AluFlagsPreserveCarry(_)))
            .expect("DEC must publish NZCV");
        assert!(dec_destination_index < dec_rflags_index);
        assert!(
            dec_nzcv_index + 1 < dec_rflags_index,
            "DEC must publish NZCV before the PF/AF graph can recycle its operands"
        );
        assert!(dec.stmts.iter().any(|s| matches!(
            s.op,
            Op::BinOp(BinOp {
                op: BinOpKind::Sub,
                size: OpSize::I8,
                ..
            })
        )));
        assert!(dec.stmts.iter().any(|s| matches!(
            s.op,
            Op::AluFlagsPreserveCarry(AluFlagsPreserveCarry {
                op: BinOpKind::Sub,
                size: OpSize::I8,
                ..
            })
        )));
    }

    #[test]
    fn decode_group5_inc_dec_rexw_register() {
        // 48 FF C0: INC rax (64-bit)
        let inc = decode_one(b"\x48\xFF\xC0", 0).unwrap();
        assert_eq!(inc.bytes_consumed, 3);
        let inc_destination_index = inc
            .stmts
            .iter()
            .position(|stmt| {
                matches!(
                    &stmt.op,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    })
                )
            })
            .expect("INC must publish RAX");
        let inc_rflags_index = inc
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("INC must publish RFLAGS");
        assert!(inc_destination_index < inc_rflags_index);
        assert!(inc.stmts.iter().any(|s| matches!(
            s.op,
            Op::BinOp(BinOp {
                op: BinOpKind::Add,
                size: OpSize::I64,
                ..
            })
        )));
        assert!(inc.stmts.iter().any(|s| matches!(
            s.op,
            Op::AluFlagsPreserveCarry(AluFlagsPreserveCarry {
                op: BinOpKind::Add,
                size: OpSize::I64,
                ..
            })
        )));

        // 48 FF C8: DEC rax (64-bit)
        let dec = decode_one(b"\x48\xFF\xC8", 0).unwrap();
        assert_eq!(dec.bytes_consumed, 3);
        let dec_destination_index = dec
            .stmts
            .iter()
            .position(|stmt| {
                matches!(
                    &stmt.op,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                        ..
                    })
                )
            })
            .expect("DEC must publish RAX");
        let dec_rflags_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("DEC must publish RFLAGS");
        assert!(dec_destination_index < dec_rflags_index);
        assert!(dec.stmts.iter().any(|s| matches!(
            s.op,
            Op::BinOp(BinOp {
                op: BinOpKind::Sub,
                size: OpSize::I64,
                ..
            })
        )));
        assert!(dec.stmts.iter().any(|s| matches!(
            s.op,
            Op::AluFlagsPreserveCarry(AluFlagsPreserveCarry {
                op: BinOpKind::Sub,
                size: OpSize::I64,
                ..
            })
        )));
    }

    #[test]
    fn decode_group3_unsupported_subop() {
        // /1 has no decode (only /0 is TEST here).
        assert_eq!(
            decode_one(b"\xF7\xC8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xF7))
        );
    }

    #[test]
    fn decode_rcl_rcr_by1_uses_carry() {
        // rcl rax, 1 (48 D1 D0) and rcr rax, 1 (48 D1 D8) emit LoadCarry +
        // StoreCarry (rotate-through-carry).
        for prog in [&b"\x48\xD1\xD0"[..], &b"\x48\xD1\xD8"[..]] {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3, "prog {prog:02X?}");
            assert!(
                d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))),
                "rcl/rcr must read CF"
            );
            assert!(
                d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))),
                "rcl/rcr must write CF"
            );
        }
    }

    #[test]
    fn decode_rcl_rcr_cl_register_direct_uses_carry() {
        let cases = [
            &b"\xD2\xD0"[..],     // rcl al, cl
            &b"\x66\xD3\xD0"[..], // rcl ax, cl
            &b"\xD3\xD0"[..],     // rcl eax, cl
            &b"\x48\xD3\xD0"[..], // rcl rax, cl
            &b"\x48\xD3\xD8"[..], // rcr rax, cl
        ];
        for prog in cases {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "prog {prog:02X?}");
            assert!(
                d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))),
                "rcl/rcr by CL must read CF"
            );
            assert!(
                d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))),
                "rcl/rcr by CL must write CF"
            );
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rcx,
                    size: actual_size
                }) if actual_size == OpSize::I8
            )));
        }
    }

    #[test]
    fn decode_rcl_rcr_imm_register_direct_uses_carry() {
        let cases = [
            &b"\xC0\xD0\x02"[..],     // rcl al, 2
            &b"\x66\xC1\xD0\x02"[..], // rcl ax, 2
            &b"\xC1\xD0\x02"[..],     // rcl eax, 2
            &b"\x48\xC1\xD0\x02"[..], // rcl rax, 2
            &b"\x48\xC1\xD8\x02"[..], // rcr rax, 2
        ];
        for prog in cases {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "prog {prog:02X?}");
            assert!(
                d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))),
                "rcl/rcr by imm must read CF"
            );
            assert!(
                d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))),
                "rcl/rcr by imm must write CF"
            );
        }
    }

    #[test]
    fn decode_rcl_rcr_memory_forms_use_carry() {
        let cases = [
            &b"\x48\xD1\x10"[..],     // rcl qword [rax], 1
            &b"\x48\xC1\x10\x02"[..], // rcl qword [rax], 2
            &b"\x48\xD3\x10"[..],     // rcl qword [rax], cl
            &b"\x48\xD1\x18"[..],     // rcr qword [rax], 1
            &b"\xC0\x10\x02"[..],     // rcl byte [rax], 2
        ];
        for prog in cases {
            let d = decode_one(prog, 0).unwrap();
            assert_eq!(d.bytes_consumed, prog.len(), "prog {prog:02X?}");
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadMem(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadCarry(_))));
            assert!(matches!(d.stmts.last().unwrap().op, Op::StoreCarry(_)));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreMem(_))));
        }
    }

    #[test]
    fn decode_group3_mul_imul_div_idiv_memory_forms() {
        let mul_cases = [
            (
                b"\x48\xF7\x20".as_slice(),
                BinOpKind::Mul,
                BinOpKind::UMulHi,
            ),
            (
                b"\x48\xF7\x28".as_slice(),
                BinOpKind::Mul,
                BinOpKind::SMulHi,
            ),
        ];
        for (bytes, lo, hi) in mul_cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadMem(LoadMem {
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp {
                    op: actual,
                    lhs: 0,
                    size: OpSize::I64,
                    ..
                }) if actual == lo
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp {
                    op: actual,
                    lhs: 0,
                    size: OpSize::I64,
                    ..
                }) if actual == hi
            )));
        }

        for (bytes, signed) in [
            (b"\x48\xF7\x30".as_slice(), false),
            (b"\x48\xF7\x38".as_slice(), true),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 3);
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadMem(LoadMem {
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::WideDiv(WideDiv {
                    signed: actual_signed,
                    result: WideDivResult::Quotient,
                    ..
                }) if actual_signed == signed
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::WideDiv(WideDiv {
                    signed: actual_signed,
                    result: WideDivResult::Remainder,
                    ..
                }) if actual_signed == signed
            )));
        }
    }

    #[test]
    fn decode_group3_mul_imul_register_direct() {
        // (reg digit, opcode byte) -> (low kind, high kind). All over rcx
        // (REX.W F7 /digit, modrm = 11 <digit> 001).
        let cases = [
            (4u8, BinOpKind::Mul, BinOpKind::UMulHi), // mul rcx
            (5u8, BinOpKind::Mul, BinOpKind::SMulHi), // imul rcx
        ];
        for (digit, lo, hi) in cases {
            let modrm = 0xC0 | (digit << 3) | 0x01; // 11 <digit> 001 (rcx)
            let d = decode_one(&[0x48, 0xF7, modrm], 0).unwrap();
            assert_eq!(d.bytes_consumed, 3, "digit {digit}");
            // LoadReg Rax, LoadReg Rcx, BinOp lo, BinOp hi, StoreReg Rax, StoreReg Rdx.
            assert_eq!(
                d.stmts[0],
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit}"
            );
            assert_eq!(
                d.stmts[2],
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: lo,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit}"
            );
            assert_eq!(
                d.stmts[3],
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: hi,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit}"
            );
            assert_eq!(
                d.stmts[4],
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit}"
            );
            assert_eq!(
                d.stmts[5],
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rdx,
                        value: 3,
                        size: OpSize::I64,
                    }),
                ),
                "digit {digit}"
            );
        }
    }

    #[test]
    fn decode_group3_byte_mul_imul_store_ax_only() {
        for (bytes, signed) in [
            (b"\xF6\xE1".as_slice(), false),
            (b"\xF6\xE9".as_slice(), true),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::Extend(Extend {
                    from_size: OpSize::I8,
                    to_size: OpSize::I64,
                    is_signed,
                    ..
                }) if is_signed == signed
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp {
                    op: BinOpKind::Mul,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I16,
                    ..
                })
            )));
            assert!(!d
                .stmts
                .iter()
                .any(|s| matches!(s.op, Op::StoreReg(StoreReg { reg: Gpr::Rdx, .. }))));
        }
    }

    #[test]
    fn decode_group3_word_dword_mul_imul_store_high_low_halves() {
        let cases = [
            (b"\x66\xF7\xE1".as_slice(), OpSize::I16, false, 16),
            (b"\xF7\xE9".as_slice(), OpSize::I32, true, 32),
        ];
        for (bytes, size, signed, shift) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::Extend(Extend {
                    from_size,
                    to_size: OpSize::I64,
                    is_signed,
                    ..
                }) if from_size == size && is_signed == signed
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::Constant(Constant {
                    value,
                    size: OpSize::I64,
                }) if value == shift
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp {
                    op: BinOpKind::Shr,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: actual,
                    ..
                }) if actual == size
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rdx,
                    size: actual,
                    ..
                }) if actual == size
            )));
        }
    }

    #[test]
    fn decode_group3_byte_div_idiv_use_ax_and_store_ax_only() {
        for (bytes, signed) in [
            (b"\xF6\xF1".as_slice(), false),
            (b"\xF6\xF9".as_slice(), true),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 2);
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rax,
                    size: OpSize::I16
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::Extend(Extend {
                    from_size: OpSize::I16,
                    to_size: OpSize::I64,
                    is_signed,
                    ..
                }) if is_signed == signed
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I16,
                    ..
                })
            )));
            assert!(!d
                .stmts
                .iter()
                .any(|s| matches!(s.op, Op::StoreReg(StoreReg { reg: Gpr::Rdx, .. }))));
        }
    }

    #[test]
    fn decode_group3_word_dword_div_idiv_use_high_low_dividend() {
        for (bytes, size, signed, shift) in [
            (b"\x66\xF7\xF1".as_slice(), OpSize::I16, false, 16),
            (b"\xF7\xF9".as_slice(), OpSize::I32, true, 32),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rdx,
                    size: actual
                }) if actual == size
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::Constant(Constant {
                    value,
                    size: OpSize::I64,
                }) if value == shift
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp {
                    op: BinOpKind::Shl,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp { op, size: OpSize::I64, .. })
                    if op == if signed { BinOpKind::SDiv } else { BinOpKind::UDiv }
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp { op, size: OpSize::I64, .. })
                    if op == if signed { BinOpKind::SMod } else { BinOpKind::UMod }
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: actual,
                    ..
                }) if actual == size
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rdx,
                    size: actual,
                    ..
                }) if actual == size
            )));
        }
    }

    #[test]
    fn decode_group3_qword_div_idiv_use_wide_dividend_ir() {
        for (bytes, signed) in [
            (b"\x48\xF7\xF1".as_slice(), false),
            (b"\x48\xF7\xF9".as_slice(), true),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, bytes.len());
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::LoadReg(LoadReg {
                    reg: Gpr::Rdx,
                    size: OpSize::I64
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::WideDiv(WideDiv {
                    signed: actual_signed,
                    result: WideDivResult::Quotient,
                    ..
                }) if actual_signed == signed
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::WideDiv(WideDiv {
                    signed: actual_signed,
                    result: WideDivResult::Remainder,
                    ..
                }) if actual_signed == signed
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rax,
                    size: OpSize::I64,
                    ..
                })
            )));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rdx,
                    size: OpSize::I64,
                    ..
                })
            )));
        }
    }

    #[test]
    fn decode_group3_not_neg_rexw() {
        let d = decode_one(b"\x48\xF7\xD0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts.last().unwrap().op,
            Op::StoreReg(StoreReg {
                size: OpSize::I64,
                ..
            })
        ));
        assert!(matches!(
            d.stmts[0].op,
            Op::LoadReg(LoadReg {
                reg: Gpr::Rax,
                size: OpSize::I64,
                ..
            })
        ));
    }

    #[test]
    fn decode_group3_neg_rexw() {
        let d = decode_one(b"\x48\xF7\xD8", 0).unwrap();
        assert_rflags_publish(&d.stmts, RflagsCarryMode::InvertArmCarry);
        assert_eq!(d.bytes_consumed, 3);
        assert!(matches!(
            d.stmts[3].op,
            Op::StoreReg(StoreReg {
                size: OpSize::I64,
                ..
            })
        ));
        assert!(matches!(
            d.stmts[2].op,
            Op::BinOp(BinOp {
                size: OpSize::I64,
                ..
            })
        ));
    }

    #[test]
    fn decode_group4_inc_dec_byte_register_sets_flags_preserving_carry() {
        let inc = decode_one(b"\xFE\xC0", 0).unwrap();
        assert_eq!(inc.bytes_consumed, 2);
        assert_eq!(
            without_flag_side_effects(&inc.stmts),
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 1,
                        rhs: 0,
                        size: OpSize::I8,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 2,
                        size: OpSize::I8,
                    }),
                ),
            ]
        );
        assert_rflags_publish(&inc.stmts, RflagsCarryMode::Preserve);

        let dec = decode_one(b"\xFE\xC8", 0).unwrap();
        assert_eq!(dec.bytes_consumed, 2);
        assert!(matches!(
            without_flag_side_effects(&dec.stmts)[2].op,
            Op::BinOp(BinOp {
                op: BinOpKind::Sub,
                size: OpSize::I8,
                ..
            })
        ));
        assert_rflags_publish(&dec.stmts, RflagsCarryMode::Preserve);
    }

    #[test]
    fn decode_group4_rejects_unsupported_subop() {
        assert_eq!(
            decode_one(b"\xFE\xD0", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xFE))
        );
    }

    #[test]
    fn decode_group5_inc_dec_call_jmp() {
        let inc = decode_one(b"\xFF\xC0", 0).unwrap();
        assert_eq!(inc.bytes_consumed, 2);
        assert!(matches!(
            without_flag_side_effects(&inc.stmts).last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rax,
                value: 2,
                size: OpSize::I32,
            })
        ));
        assert_rflags_publish(&inc.stmts, RflagsCarryMode::Preserve);

        let dec = decode_one(b"\xFF\xCB", 0).unwrap();
        assert_eq!(dec.bytes_consumed, 2);
        assert!(matches!(
            without_flag_side_effects(&dec.stmts).last().unwrap().op,
            Op::StoreReg(StoreReg {
                reg: Gpr::Rbx,
                value: 2,
                size: OpSize::I32,
            })
        ));
        assert_rflags_publish(&dec.stmts, RflagsCarryMode::Preserve);

        let call = decode_one_at(b"\xFF\xD0", 0, 0x4000).unwrap();
        assert_eq!(call.bytes_consumed, 2);
        assert_eq!(
            call.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    // Near indirect call forces a 64-bit target load.
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::CallReg(CallReg {
                        target: 0,
                        return_guest_pc: 0x4002,
                    }),
                ),
            ]
        );

        let jmp = decode_one(b"\xFF\xE0", 0).unwrap();
        assert_eq!(jmp.bytes_consumed, 2);
        assert_eq!(
            jmp.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    // Near indirect jump forces a 64-bit target load.
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::JumpReg(JumpReg { target: 0 }),),
            ]
        );
    }

    #[test]
    fn decode_group5_rip_relative_jump_uses_next_instruction_pc() {
        let d = decode_one_at(b"\xFF\x25\xA2\x0D\x00\x00", 0, 0x1_4000_15B0).unwrap();
        assert_eq!(d.bytes_consumed, 6);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::Constant(Constant {
                        value: 0x1_4000_2358,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadMem(LoadMem {
                        addr: 0,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::JumpReg(JumpReg { target: 1 })),
            ]
        );
    }

    #[test]
    fn decode_group5_memory_operands_rexw() {
        let inc = decode_one_at(b"\x48\xFF\x00", 0, 0x3000).unwrap();
        assert_eq!(inc.bytes_consumed, 3);
        let inc_destination_index = inc
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreMem(_)))
            .expect("INC must publish its memory destination");
        let inc_rflags_index = inc
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("INC must publish RFLAGS");
        assert!(inc_destination_index < inc_rflags_index);

        let dec = decode_one_at(b"\x48\xFF\x08", 0, 0x3000).unwrap();
        assert_eq!(dec.bytes_consumed, 3);
        let dec_destination_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreMem(_)))
            .expect("DEC must publish its memory destination");
        let dec_rflags_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("DEC must publish RFLAGS");
        assert!(dec_destination_index < dec_rflags_index);

        let call = decode_one_at(b"\x48\xFF\x10", 0, 0x3000).unwrap();
        assert_eq!(call.bytes_consumed, 3);
        match call.stmts.last().unwrap() {
            Stmt {
                op:
                    Op::CallReg(CallReg {
                        target,
                        return_guest_pc,
                    }),
                ..
            } => {
                assert_eq!(*target, 1);
                assert_eq!(*return_guest_pc, 0x3003);
            }
            other => panic!("unexpected stmt: {other:?}"),
        }

        let jmp = decode_one_at(b"\x48\xFF\x20", 0, 0x3000).unwrap();
        assert_eq!(jmp.bytes_consumed, 3);
        match jmp.stmts.last().unwrap() {
            Stmt {
                op: Op::JumpReg(JumpReg { target }),
                ..
            } => assert_eq!(*target, 1),
            other => panic!("unexpected stmt: {other:?}"),
        }

        let push = decode_one_at(b"\x48\xFF\x30", 0, 0x3000).unwrap();
        assert_eq!(push.bytes_consumed, 3);
        match push.stmts.last().unwrap() {
            Stmt {
                op:
                    Op::StoreMem(StoreMem {
                        value,
                        size: OpSize::I64,
                        ..
                    }),
                ..
            } => assert_eq!(*value, 1),
            other => panic!("unexpected stmt: {other:?}"),
        }
    }

    #[test]
    fn decode_group5_memory_operands() {
        let inc = decode_one(b"\xFF\x00", 0).unwrap();
        assert_eq!(inc.bytes_consumed, 2);
        let inc_destination_index = inc
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreMem(_)))
            .expect("INC must publish its memory destination");
        let inc_rflags_index = inc
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("INC must publish RFLAGS");
        assert!(inc_destination_index < inc_rflags_index);

        let dec = decode_one(b"\xFF\x08", 0).unwrap();
        assert_eq!(dec.bytes_consumed, 2);
        let dec_destination_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreMem(_)))
            .expect("DEC must publish its memory destination");
        let dec_rflags_index = dec
            .stmts
            .iter()
            .position(|stmt| matches!(&stmt.op, Op::StoreRflagsFromNzcv(_)))
            .expect("DEC must publish RFLAGS");
        assert!(dec_destination_index < dec_rflags_index);

        let call = decode_one_at(b"\xFF\x10", 0, 0x3000).unwrap();
        assert_eq!(call.bytes_consumed, 2);
        match call.stmts.last().unwrap() {
            Stmt {
                op:
                    Op::CallReg(CallReg {
                        target,
                        return_guest_pc,
                    }),
                ..
            } => {
                assert_eq!(*target, 1);
                assert_eq!(*return_guest_pc, 0x3002);
            }
            other => panic!("unexpected stmt: {other:?}"),
        }

        let jmp = decode_one(b"\xFF\x20", 0).unwrap();
        assert_eq!(jmp.bytes_consumed, 2);
        match jmp.stmts.last().unwrap() {
            Stmt {
                op: Op::JumpReg(JumpReg { target }),
                ..
            } => assert_eq!(*target, 1),
            other => panic!("unexpected stmt: {other:?}"),
        }
    }

    #[test]
    fn decode_group5_push_reg() {
        let d = decode_one(b"\xFF\xF0", 0).unwrap();
        assert_eq!(d.bytes_consumed, 2);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::RspAdjust(RspAdjust { delta_bytes: -8 })),
                Stmt::new(
                    Some(2),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    None,
                    Op::StoreMem(StoreMem {
                        addr: 2,
                        value: 0,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_group5_unsupported_subop() {
        assert_eq!(
            decode_one(b"\xFF\xF8", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xFF))
        );
    }

    #[test]
    fn decode_cond_jump_rel32_requires_restrictions() {
        assert_eq!(
            decode_one(b"\xF3\x0F\x80\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x80))
        );
        assert_eq!(
            decode_one(b"\x66\x0F\x80\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x80))
        );
        assert_eq!(
            decode_one(b"\x4F\x0F\x80\x00\x00\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x80))
        );
    }

    #[test]
    fn decode_fixed_two_byte_system_traps() {
        for &[opcode, expected_len] in &[
            [0x06, 2],
            [0x07, 2],
            [0x30, 2],
            [0x32, 2],
            [0x33, 2],
            [0x34, 2],
            [0x35, 2],
            [0xAA, 2],
        ] {
            let bytes = [0x0F, opcode];
            let d = decode_one(&bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, expected_len as usize);
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\x66\x0F\x32", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x32))
        );
    }

    #[test]
    fn decode_descriptor_group_privileged_traps_and_consumes_operands() {
        for bytes in [
            b"\x0F\x00\x10".as_slice(),
            b"\x0F\x00\x18".as_slice(),
            b"\x0F\x00\x50\x10".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\x0F\x00\x00", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x00))
        );
        assert_eq!(
            decode_one(b"\x66\x0F\x00\x10", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x00))
        );
    }

    #[test]
    fn decode_system_group_invlpg_traps_and_consumes_memory_operand() {
        let d = decode_one(b"\x0F\x01\x78\x10", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![Stmt::new(
                None,
                Op::Trap(Trap {
                    kind: TrapKind::Sigill,
                }),
            )]
        );

        for bytes in [
            b"\x0F\x01\x10".as_slice(),
            b"\x0F\x01\x18".as_slice(),
            b"\x0F\x01\xF0".as_slice(),
            b"\x0F\x01\xC1".as_slice(),
            b"\x0F\x01\xC2".as_slice(),
            b"\x0F\x01\xC3".as_slice(),
            b"\x0F\x01\xC4".as_slice(),
            b"\x0F\x01\xC8".as_slice(),
            b"\x0F\x01\xC9".as_slice(),
            b"\x0F\x01\xCA".as_slice(),
            b"\x0F\x01\xCB".as_slice(),
            b"\x0F\x01\xCF".as_slice(),
            b"\x0F\x01\xD1".as_slice(),
            b"\x0F\x01\xD4".as_slice(),
            b"\x0F\x01\xD8".as_slice(),
            b"\x0F\x01\xDF".as_slice(),
            b"\x0F\x01\xF8".as_slice(),
        ] {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(
                d.stmts,
                vec![Stmt::new(
                    None,
                    Op::Trap(Trap {
                        kind: TrapKind::Sigill,
                    }),
                )]
            );
        }

        assert_eq!(
            decode_one(b"\x0F\x01\xF9", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x01))
        );
        assert_eq!(
            decode_one(b"\x66\x0F\x01\x38", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0x01))
        );
    }

    #[test]
    fn unsupported_opcode() {
        let r = decode_one(b"\x0F\x00", 0);
        assert!(r.is_err());
    }

    #[test]
    fn decode_pushfq_pushes_reserved_bit_and_persistent_rflags() {
        // 9C PUSHFQ: rsp_new = rsp - 8; [rsp_new] = rflags | 0x2; rsp = rsp_new.
        let d = decode_one(b"\x9C", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 8,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Sub,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(Some(3), Op::LoadRflags(LoadRflags)),
                Stmt::new(
                    Some(4),
                    Op::Constant(Constant {
                        value: 2,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(5),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Or,
                        lhs: 3,
                        rhs: 4,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    None,
                    Op::StoreMemTSO(StoreMemTSO {
                        addr: 2,
                        value: 5,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rsp,
                        value: 2,
                        size: OpSize::I64,
                    })
                ),
            ]
        );
    }

    #[test]
    fn decode_popfq_restores_persistent_rflags() {
        // 9D POPFQ: flags = [rsp]; rflags = flags; rsp = rsp + 8.
        let d = decode_one(b"\x9D", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rsp,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadMemTSO(LoadMemTSO {
                        addr: 0,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(None, Op::StoreRflags(StoreRflags { value: 1 })),
                Stmt::new(
                    Some(3),
                    Op::Constant(Constant {
                        value: 8,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Add,
                        lhs: 0,
                        rhs: 3,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rsp,
                        value: 4,
                        size: OpSize::I64,
                    })
                ),
            ]
        );
    }

    #[test]
    fn decode_lahf_loads_persistent_flags_into_ah() {
        // 9F LAHF: AH = SF:ZF:0:AF:0:PF:1:CF from persistent RFLAGS.
        let d = decode_one(b"\x9F", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(Some(0), Op::LoadRflags(LoadRflags)),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 0xD7,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(3),
                    Op::Constant(Constant {
                        value: 8,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 2,
                        rhs: 3,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(5),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(6),
                    Op::Constant(Constant {
                        value: !0xFF00_u64,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(7),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 5,
                        rhs: 6,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(8),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Or,
                        lhs: 7,
                        rhs: 4,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    None,
                    Op::StoreReg(StoreReg {
                        reg: Gpr::Rax,
                        value: 8,
                        size: OpSize::I64,
                    })
                ),
            ]
        );
    }

    #[test]
    fn decode_sahf_stores_ah_into_persistent_flags() {
        // 9E SAHF: copy AH SF/ZF/AF/PF/CF into persistent RFLAGS; OF is preserved.
        let d = decode_one(b"\x9E", 0).unwrap();
        assert_eq!(d.bytes_consumed, 1);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 8,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(2),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shr,
                        lhs: 0,
                        rhs: 1,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(3),
                    Op::Constant(Constant {
                        value: 0xD5,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 2,
                        rhs: 3,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(Some(5), Op::LoadRflags(LoadRflags)),
                Stmt::new(
                    Some(6),
                    Op::Constant(Constant {
                        value: !0xD5_u64,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(7),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 5,
                        rhs: 6,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(8),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Or,
                        lhs: 7,
                        rhs: 4,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(None, Op::StoreRflags(StoreRflags { value: 8 })),
            ]
        );
    }

    #[test]
    fn decode_pushfq_popfq_reject_prefixes() {
        // C++ rejects the 0x66 override, F3, and any REX for 9C/9D.
        for prog in [
            &b"\x66\x9C"[..], // operand-size override
            &b"\xF3\x9C"[..], // F3
            &b"\x48\x9C"[..], // REX.W
        ] {
            assert_eq!(
                decode_one(prog, 0),
                Err(crate::DecodeError::UnsupportedOpcode(0x9C)),
                "pushfq prefix {prog:02X?}"
            );
        }
        for prog in [&b"\x66\x9D"[..], &b"\xF3\x9D"[..], &b"\x48\x9D"[..]] {
            assert_eq!(
                decode_one(prog, 0),
                Err(crate::DecodeError::UnsupportedOpcode(0x9D)),
                "popfq prefix {prog:02X?}"
            );
        }
    }

    #[test]
    fn decode_lahf_sahf_reject_prefixes() {
        for prog in [
            &b"\x66\x9F"[..], // operand-size override
            &b"\xF3\x9F"[..], // F3
            &b"\x48\x9F"[..], // REX.W
        ] {
            assert_eq!(
                decode_one(prog, 0),
                Err(crate::DecodeError::UnsupportedOpcode(0x9F)),
                "lahf prefix {prog:02X?}"
            );
        }
        for prog in [&b"\x66\x9E"[..], &b"\xF3\x9E"[..], &b"\x48\x9E"[..]] {
            assert_eq!(
                decode_one(prog, 0),
                Err(crate::DecodeError::UnsupportedOpcode(0x9E)),
                "sahf prefix {prog:02X?}"
            );
        }
    }

    #[test]
    fn decode_bt_rm64_reg_publishes_tested_bit_to_carry() {
        // Exact Oh My Posh sequence: BT rdx, rax (48 0F A3 C2).
        let d = decode_one(b"\x48\x0F\xA3\xC2", 0).unwrap();
        assert_eq!(d.bytes_consumed, 4);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rdx,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(1),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rax,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 63,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 1,
                        rhs: 2,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shr,
                        lhs: 0,
                        rhs: 3,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(5),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(
                    Some(6),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 4,
                        rhs: 5,
                        size: OpSize::I64,
                    }),
                ),
                Stmt::new(None, Op::StoreCarry(StoreCarry { value: 6 })),
                Stmt::new(
                    Some(8),
                    Op::CmpFlags(CmpFlags {
                        lhs: 6,
                        rhs: 5,
                        size: OpSize::I64,
                    }),
                ),
            ]
        );
    }

    #[test]
    fn decode_bt_rm_reg_honors_operand_size_and_rejects_unimplemented_memory() {
        let d32 = decode_one(b"\x0F\xA3\xC2", 0).unwrap();
        assert_eq!(d32.bytes_consumed, 3);
        assert!(d32.stmts.iter().all(|stmt| match &stmt.op {
            Op::LoadReg(x) => x.size == OpSize::I32,
            Op::Constant(x) => x.size == OpSize::I32,
            Op::BinOp(x) => x.size == OpSize::I32,
            Op::CmpFlags(x) => x.size == OpSize::I32,
            Op::StoreCarry(_) => true,
            _ => false,
        }));

        let d16 = decode_one(b"\x66\x0F\xA3\xC2", 0).unwrap();
        assert!(d16.stmts.iter().any(|stmt| matches!(
            stmt.op,
            Op::LoadReg(LoadReg {
                size: OpSize::I16,
                ..
            })
        )));
        assert_eq!(
            decode_one(b"\x48\x0F\xA3\x02", 0),
            Err(crate::DecodeError::UnsupportedOpcode(0xA3))
        );
    }

    #[test]
    fn exclusive_bit_string_forms_stay_out_of_the_shared_decoder() {
        let code = [0xf0, 0x48, 15, 0xab, 5, 0xd3, 0x42, 0xa4, 0xff];
        for i in 0..code.len() {
            assert_eq!(
                system_bit_memory64(&code[..i], 0),
                Err(crate::DecodeError::Truncated)
            );
        }
        let d = system_bit_memory64(&code, 0xffff_ffff_83b0_5bc4).unwrap();
        assert_eq!(d.bytes_consumed, 9);
        assert!(d.stmts.iter().any(|s| matches!(
            s.op,
            Op::Constant(Constant {
                value: 0xffff_ffff_8354_9ea0,
                ..
            })
        )));
        assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
        assert!(decode_one(&code, 0).is_err());
        for op in [0xa3, 0xab, 0xb3, 0xbb] {
            let d = system_bit_memory64(&[15, op, 3], 0).unwrap();
            assert_eq!(
                d.stmts.iter().any(|s| matches!(s.op, Op::StoreMem(_))),
                op != 0xa3
            );
            assert!(system_bit_memory64(&[0xf0, 15, op, 0xc3], 0).is_err());
        }
        for bytes in [&[0xf0, 15, 0xa3, 3][..], &[0xf0, 15, 0xba, 0x23, 4]] {
            assert_eq!(
                system_bit_memory64(bytes, 0),
                Err(crate::DecodeError::InvalidLock)
            );
        }
    }
    #[test]
    fn decode_bt_rm64_imm8_no_store() {
        // BT rcx, 4 -> 48 0F BA E1 04 (modrm 0xE1 = 11 100 001: reg=4(BT), rm=1(rcx)).
        let d = decode_one(b"\x48\x0F\xBA\xE1\x04", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts,
            vec![
                Stmt::new(
                    Some(0),
                    Op::LoadReg(LoadReg {
                        reg: Gpr::Rcx,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(1),
                    Op::Constant(Constant {
                        value: 4,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(2),
                    Op::Constant(Constant {
                        value: 1,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(3),
                    Op::BinOp(BinOp {
                        op: BinOpKind::Shl,
                        lhs: 2,
                        rhs: 1,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(4),
                    Op::BinOp(BinOp {
                        op: BinOpKind::And,
                        lhs: 0,
                        rhs: 3,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(5),
                    Op::Constant(Constant {
                        value: 0,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(
                    Some(6),
                    Op::Compare(Compare {
                        cc: CondCode::Ne,
                        lhs: 4,
                        rhs: 5,
                        size: OpSize::I64,
                    })
                ),
                Stmt::new(None, Op::StoreCarry(StoreCarry { value: 6 })),
                Stmt::new(
                    Some(8),
                    Op::CmpFlags(CmpFlags {
                        lhs: 6,
                        rhs: 2,
                        size: OpSize::I64,
                    })
                ),
            ]
        );
    }

    #[test]
    fn decode_bts_rm64_imm8_stores_or() {
        // BTS rcx, 4 -> 48 0F BA E9 04 (modrm 0xE9 = 11 101 001: reg=5(BTS), rm=1).
        let d = decode_one(b"\x48\x0F\xBA\xE9\x04", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        // newval = src | mask, stored back to rcx.
        assert_eq!(
            d.stmts[5],
            Stmt::new(
                Some(5),
                Op::BinOp(BinOp {
                    op: BinOpKind::Or,
                    lhs: 0,
                    rhs: 3,
                    size: OpSize::I64,
                })
            )
        );
        assert_eq!(
            d.stmts[6],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rcx,
                    value: 5,
                    size: OpSize::I64,
                })
            )
        );
        assert!(d
            .stmts
            .iter()
            .any(|s| matches!(s.op, Op::StoreCarry(StoreCarry { value: 8 }))));
        // CmpFlags still present last as the transient carry bridge.
        assert_eq!(
            d.stmts.last().unwrap().op,
            Op::CmpFlags(CmpFlags {
                lhs: 8,
                rhs: 2,
                size: OpSize::I64,
            })
        );
    }

    #[test]
    fn decode_btr_rm64_imm8_stores_and_not() {
        // BTR rcx, 4 -> 48 0F BA F1 04 (modrm 0xF1 = 11 110 001: reg=6(BTR), rm=1).
        let d = decode_one(b"\x48\x0F\xBA\xF1\x04", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        // all_ones (5), inv_mask = mask ^ all_ones (6), newval = src & inv_mask (7).
        assert_eq!(
            d.stmts[5],
            Stmt::new(
                Some(5),
                Op::Constant(Constant {
                    value: u64::MAX,
                    size: OpSize::I64,
                })
            )
        );
        assert_eq!(
            d.stmts[6],
            Stmt::new(
                Some(6),
                Op::BinOp(BinOp {
                    op: BinOpKind::Xor,
                    lhs: 3,
                    rhs: 5,
                    size: OpSize::I64,
                })
            )
        );
        assert_eq!(
            d.stmts[7],
            Stmt::new(
                Some(7),
                Op::BinOp(BinOp {
                    op: BinOpKind::And,
                    lhs: 0,
                    rhs: 6,
                    size: OpSize::I64,
                })
            )
        );
        assert_eq!(
            d.stmts[8],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rcx,
                    value: 7,
                    size: OpSize::I64,
                })
            )
        );
    }

    #[test]
    fn decode_btc_rm64_imm8_stores_xor() {
        // BTC rcx, 4 -> 48 0F BA F9 04 (modrm 0xF9 = 11 111 001: reg=7(BTC), rm=1).
        let d = decode_one(b"\x48\x0F\xBA\xF9\x04", 0).unwrap();
        assert_eq!(d.bytes_consumed, 5);
        assert_eq!(
            d.stmts[5],
            Stmt::new(
                Some(5),
                Op::BinOp(BinOp {
                    op: BinOpKind::Xor,
                    lhs: 0,
                    rhs: 3,
                    size: OpSize::I64,
                })
            )
        );
        assert_eq!(
            d.stmts[6],
            Stmt::new(
                None,
                Op::StoreReg(StoreReg {
                    reg: Gpr::Rcx,
                    value: 5,
                    size: OpSize::I64,
                })
            )
        );
    }

    #[test]
    fn decode_bt_group_memory_forms() {
        let bt = decode_one(b"\x0F\xBA\x21\x04", 0).unwrap();
        assert_eq!(bt.bytes_consumed, 4);
        assert!(bt.stmts.iter().any(|s| matches!(s.op, Op::LoadMem(_))));
        assert!(!bt.stmts.iter().any(|s| matches!(s.op, Op::StoreMem(_))));
        assert!(bt.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
        assert!(matches!(bt.stmts.last().unwrap().op, Op::CmpFlags(_)));

        let cases = [
            (b"\x0F\xBA\x29\x04".as_slice(), BinOpKind::Or), // BTS [rcx], 4
            (b"\x0F\xBA\x31\x04".as_slice(), BinOpKind::And), // BTR [rcx], 4
            (b"\x0F\xBA\x39\x04".as_slice(), BinOpKind::Xor), // BTC [rcx], 4
        ];
        for (bytes, op) in cases {
            let d = decode_one(bytes, 0).unwrap();
            assert_eq!(d.bytes_consumed, 4);
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::LoadMem(_))));
            assert!(d.stmts.iter().any(|s| matches!(
                s.op,
                Op::BinOp(BinOp {
                    op: actual,
                    size: OpSize::I32,
                    ..
                }) if actual == op
            )));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreMem(_))));
            assert!(d.stmts.iter().any(|s| matches!(s.op, Op::StoreCarry(_))));
            assert!(matches!(d.stmts.last().unwrap().op, Op::CmpFlags(_)));
        }
    }

    #[test]
    fn decode_bt_group_immediate_masks_by_operand_and_leaves_displacement_intact() {
        for (prefix, size) in [
            (&[0x66][..], OpSize::I16),
            (&[][..], OpSize::I32),
            (&[0x48][..], OpSize::I64),
        ] {
            for mr in [0x21, 0x29, 0x31, 0x39, 0xe1, 0xe9, 0xf1, 0xf9] {
                let bytes = [prefix, &[15, 0xba, mr, 0x43]].concat();
                let mut masked = bytes.clone();
                *masked.last_mut().unwrap() = 3;
                let d = decode_one(&bytes, 0).unwrap();
                assert_eq!(d.bytes_consumed, bytes.len());
                assert_eq!(d.stmts, decode_one(&masked, 0).unwrap().stmts);
                assert!(d.stmts.iter().any(|s| match s.op {
                    Op::LoadMem(LoadMem { size: actual, .. }) if mr < 0xc0 => actual == size,
                    Op::LoadReg(LoadReg { size: actual, .. }) if mr >= 0xc0 => actual == size,
                    _ => false,
                }));
            }
        }
        for invalid in [
            &[0xf0, 15, 0xba, 0x29, 0][..],
            &[0xf3, 15, 0xba, 0xe1, 0],
            &[15, 0xba, 0xd9, 0],
        ] {
            assert!(decode_one(invalid, 0).is_err());
        }
    }
}

//! Porte de pciutils 3.14.0 ls-caps-vendor.c (traduzido e revisado à mão).
#![allow(unused_mut, unused_variables, unused_assignments, unused_parens, unused_imports)]
use crate::fmt::{flag, putchar, BIT, BITS, TABLE};
use crate::header::*;
use crate::pci::*;

impl L {

// #include <stdio.h>
// #include <string.h>

// #include "lspci.h"

    pub fn show_vendor_caps_virtio(&mut self, d: usize, mut wh: u32, mut cap: u32) -> u32
{
  let mut length: u32 = BITS(cap, 0, 8);
  let mut typ: u32 = BITS(cap, 8, 8);
  let mut tname: &str = "";
  let mut offset: u32 = 0;
  let mut size: u32 = 0;
  let mut offset_hi: u32 = 0;
  let mut size_hi: u32 = 0;

  if length < 16
  {
    return 0;
  }
  if !self.config_fetch(d, wh, length)
  {
    return 0;
  }

  match typ
    {
      1 => {
      tname = "CommonCfg";
      }
      2 => {
      tname = "Notify";
      }
      3 => {
      tname = "ISR";
      }
      4 => {
      tname = "DeviceCfg";
      }
      8 => {
      tname = "SharedMemory";
      }
      _ => {
      tname = "<unknown>";
      }
    }

  pf!("VirtIO: %s\n", tname);

  if self.verbose < 2
  {
    return 1;
  }

  offset = self.l(d, wh + 8);
  size = self.l(d, wh + 12);
  if typ != 8
  {
    pf!("\t\tBAR=%d offset=%08x size=%08x", self.b(d, wh +  4), offset, size);
  }
  else
  {
    offset_hi = self.l(d, wh + 16);
    size_hi = self.l(d, wh + 20);
    pf!("\t\tBAR=%d offset=%016llx size=%016llx id=%d", self.b(d, wh +  4), (offset as u64) | (offset_hi as u64) << 32, (size as u64) | (size_hi as u64) << 32, self.b(d, wh + 5));
  }

  if typ == 2 && length >= 20
  {
    pf!(" multiplier=%08x", self.l(d, wh+16));
  }

  pf!("\n");
  return 1;
}

    pub fn show_vendor_caps_intel(&mut self, d: usize, mut wh: u32, mut cap: u32) -> u32
{
  let mut length: u32 = BITS(cap, 0, 8);
  let mut version: u32 = BITS(cap, 8, 4);
  let mut typ: u32 = BITS(cap, 12, 4);
  let mut l: u32 = 0;

  if typ == 0
    {
      pf!("Intel Capabilities v%d\n", version);
      

      if version != 1
      {
        return 1;
      }
    }
  else if typ == 1
    {
      pf!("Intel Feature Detection\n");
      

      return 1;
    }
  else
    {
      pf!("Intel <unknown>\n");
      return 1;
    }

  if !self.config_fetch(d, wh, length)
  {
    return 0;
  }

  
  if length >= 8
    {
      l = self.l(d, wh + 4);
      pf!("\t\tCapA:");
      pf!(" Peg60Dis%c", flag(l, BIT(31)));
      pf!(" Peg12Dis%c", flag(l, BIT(30)));
      pf!(" Peg11Dis%c", flag(l, BIT(29)));
      pf!(" Peg10Dis%c", flag(l, BIT(28)));
      pf!(" PeLWUDis%c", flag(l, BIT(27)));
      pf!(" DmiWidth=x%u", if (l & BIT(26)) != 0 { 2 } else { 4 });
      pf!("\n\t\t     ");
      pf!(" EccDis%c", flag(l, BIT(25)));
      pf!(" ForceEccEn%c", flag(l, BIT(24)));
      pf!(" VTdDis%c", flag(l, BIT(23)));
      pf!(" DmiG2Dis%c", flag(l, BIT(22)));
      pf!(" PegG2Dis%c", flag(l, BIT(21)));
      pf!(" DDRMaxSize=");
      if BITS(l, 19, 2) == 0
      {
        pf!("Unlimited");
      }
      else
      {
        pf!("%gGB/chan", (512 * (1 << ((3-BITS(l, 19, 2))*2))) as f64 / 1024.0);
      }
      pf!("\n\t\t     ");
      pf!(" 1NDis%c", flag(l, BIT(17)));
      pf!(" CDDis%c", flag(l, BIT(15)));
      pf!(" DDPCDis%c", flag(l, BIT(14)));
      pf!(" X2APICEn%c", flag(l, BIT(13)));
      pf!(" PDCDis%c", flag(l, BIT(12)));
      pf!(" IGDis%c", flag(l, BIT(11)));
      pf!(" CDID=%u", BITS(l, 8, 2));
      pf!(" CRID=%u", BITS(l, 4, 4));
      pf!("\n\t\t     ");
      pf!(" DDROCCAP%c", flag(l, BIT(3)));
      pf!(" OCEn%c", flag(l, BIT(2)));
      pf!(" DDRWrtVrefEn%c", flag(l, BIT(1)));
      pf!(" DDR3LEn%c", flag(l, BIT(0)));
      pf!("\n");
    }

  
  if length >= 12
    {
      l = self.l(d, wh + 8);
      pf!("\t\tCapB:");
      pf!(" ImguDis%c", flag(l, BIT(31)));
      pf!(" OCbySSKUCap%c", flag(l, BIT(30)));
      pf!(" OCbySSKUEn%c", flag(l, BIT(29)));
      pf!(" SMTCap%c", flag(l, BIT(28)));
      pf!(" CacheSzCap 0x%x", BITS(l, 25, 3));
      pf!("\n\t\t     ");
      pf!(" SoftBinCap%c", flag(l, BIT(24)));
      pf!(" DDR3MaxFreqWithRef100=");
      if BITS(l, 21, 3) == 0
      {
        pf!("Disabled");
      }
      else if BITS(l, 21, 3) == 7
      {
        pf!("Unlimited");
      }
      else
      {
        pf!("%uMHz", (6+BITS(l, 21, 3)) * 200);
      }
      pf!(" PegG3Dis%c", flag(l, BIT(20)));
      pf!("\n\t\t     ");
      pf!(" PkgTyp%c", flag(l, BIT(19)));
      pf!(" AddGfxEn%c", flag(l, BIT(18)));
      pf!(" AddGfxCap%c", flag(l, BIT(17)));
      pf!(" PegX16Dis%c", flag(l, BIT(16)));
      pf!(" DmiG3Dis%c", flag(l, BIT(15)));
      pf!(" GmmDis%c", flag(l, BIT(8)));
      pf!("\n\t\t     ");
      pf!(" DDR3MaxFreq=%uMHz", (11-BITS(l, 4, 2)) * 2666 / 10);
      pf!(" LPDDR3En%c", flag(l, BIT(2)));
      pf!("\n");
    }

  
  if length >= 16
    {
      l = self.l(d, wh + 12);
      pf!("\t\tCapC:");
      pf!(" PegG4Dis%c", flag(l, BIT(28)));
      pf!(" DDR4MaxFreq=");
      if BITS(l, 23, 4) == 0
      {
        pf!("Unlimited");
      }
      else
      {
        pf!("%uMHz", BITS(l, 0, 4) * 2666 / 10);
      }
      pf!(" LPDDREn%c", flag(l, BIT(22)));
      pf!(" LPDDR4MaxFreq=");
      if BITS(l, 17, 4) == 0
      {
        pf!("Unlimited");
      }
      else
      {
        pf!("%uMHz", BITS(l, 0, 4) * 2666 / 10);
      }
      pf!(" LPDDR4En%c", flag(l, BIT(16)));
      pf!("\n\t\t     ");
      pf!(" QClkGvDis%c", flag(l, BIT(14)));
      pf!(" SgxDis%c", flag(l, BIT(9)));
      pf!(" BClkOC=%s", if BITS(l, 7, 2) == 0 { "Disabled" } else { if BITS(l, 7, 2) == 1 { "115MHz" } else { if BITS(l, 7, 2) == 2 { "130MHz" } else { "Unlimited" } } });
      pf!(" IddDis%c", flag(l, BIT(6)));
      pf!(" Pipe3Dis%c", flag(l, BIT(5)));
      pf!(" Gear1MaxFreq=");
      if BITS(l, 0, 4) == 0
      {
        pf!("Unlimited");
      }
      else
      {
        pf!("%uMHz", BITS(l, 0, 4) * 2666 / 10);
      }
      pf!("\n");
    }

  return 1;
}

    pub fn do_show_vendor_caps(&mut self, d: usize, mut wh: u32, mut cap: u32) -> u32
{
  match self.devs[d].vendor_id
    {
      0x1af4 => {
      if self.devs[d].device_id >= 0x1000 && self.devs[d].device_id <= 0x107f
      {
	return self.show_vendor_caps_virtio(d, wh, cap);
      }
      }
      0x8086 => {
      return self.show_vendor_caps_intel(d, wh, cap);
      }
      _ => {}
    }
  return 0;
}

    pub fn show_vendor_caps(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  pf!("Vendor Specific Information: ");
  if (self.do_show_vendor_caps(d, wh, cap)) == 0
  {
    pf!("Len=%02x <?>\n", BITS(cap, 0, 8));
  }
}

}

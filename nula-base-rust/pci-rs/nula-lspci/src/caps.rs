//! Porte de pciutils 3.14.0 ls-caps.c (traduzido e revisado à mão).
#![allow(unused_mut, unused_variables, unused_assignments, unused_parens, unused_imports)]
use crate::fmt::{flag, putchar, BIT, BITS, TABLE};
use crate::header::*;
use crate::pci::*;

impl L {

// #include <stdio.h>
// #include <string.h>
// #include <stdlib.h>

// #include "lspci.h"

    pub fn cap_pm(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  let mut t: u32 = 0; let mut b: u32 = 0;
  let pm_aux_current: [u32; 8] = [0, 55, 100, 160, 220, 270, 320, 375];

  pf!("Power Management version %d\n", cap & PCI_PM_CAP_VER_MASK);
  if self.verbose < 2
  {
    return;
  }
  pf!("\t\tFlags: PMEClk%c DSI%c D1%c D2%c AuxCurrent=%dmA PME(D0%c,D1%c,D2%c,D3hot%c,D3cold%c)\n", flag(cap, PCI_PM_CAP_PME_CLOCK), flag(cap, PCI_PM_CAP_DSI), flag(cap, PCI_PM_CAP_D1), flag(cap, PCI_PM_CAP_D2), pm_aux_current[((cap & PCI_PM_CAP_AUX_C_MASK) >> 6) as usize], flag(cap, PCI_PM_CAP_PME_D0), flag(cap, PCI_PM_CAP_PME_D1), flag(cap, PCI_PM_CAP_PME_D2), flag(cap, PCI_PM_CAP_PME_D3_HOT), flag(cap, PCI_PM_CAP_PME_D3_COLD));
  if !self.config_fetch(d, wh + PCI_PM_CTRL, PCI_PM_SIZEOF - PCI_PM_CTRL)
  {
    return;
  }
  t = self.w(d, wh + PCI_PM_CTRL);
  pf!("\t\tStatus: D%d NoSoftRst%c PME-Enable%c DSel=%d DScale=%d PME%c\n", t & PCI_PM_CTRL_STATE_MASK, flag(t, PCI_PM_CTRL_NO_SOFT_RST), flag(t, PCI_PM_CTRL_PME_ENABLE), (t & PCI_PM_CTRL_DATA_SEL_MASK) >> 9, (t & PCI_PM_CTRL_DATA_SCALE_MASK) >> 13, flag(t, PCI_PM_CTRL_PME_STATUS));
  b = self.b(d, wh + PCI_PM_PPB_EXTENSIONS);
  if (b) != 0
  {
    pf!("\t\tBridge: PM%c B3%c\n", flag(b, PCI_PM_BPCC_ENABLE), flag(!b, PCI_PM_PPB_B2_B3));
  }
}

    pub fn format_agp_rate(&mut self, mut rate: u32, mut agp3: u32) -> String {
        let mut buf = String::new();
        for i in 0..=2u32 {
            if rate & (1 << i) != 0 {
                if !buf.is_empty() {
                    buf.push(',');
                }
                buf += &sf!("x%d", 1u32 << (i + 2 * agp3));
            }
        }
        if buf.is_empty() {
            buf.push_str("<none>");
        }
        buf
    }

    pub fn cap_agp(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  let mut t: u32 = 0;
  let mut rate = String::new();
  let mut ver: u32 = 0; let mut rev: u32 = 0;
  let mut agp3: u32 = 0;

  ver = (cap >> 4) & 0x0f;
  rev = cap & 0x0f;
  pf!("AGP version %x.%x\n", ver, rev);
  if self.verbose < 2
  {
    return;
  }
  if !self.config_fetch(d, wh + PCI_AGP_STATUS, PCI_AGP_SIZEOF - PCI_AGP_STATUS)
  {
    return;
  }
  t = self.l(d, wh + PCI_AGP_STATUS);
  if ver >= 3 && (t & PCI_AGP_STATUS_AGP3) != 0
  {
    agp3 = 1;
  }
  rate = self.format_agp_rate(t & 7, agp3);
  pf!("\t\tStatus: RQ=%d Iso%c ArqSz=%d Cal=%d SBA%c ITACoh%c GART64%c HTrans%c 64bit%c FW%c AGP3%c Rate=%s\n", ((t & PCI_AGP_STATUS_RQ_MASK) >> 24) + 1, flag(t, PCI_AGP_STATUS_ISOCH), ((t & PCI_AGP_STATUS_ARQSZ_MASK) >> 13), ((t & PCI_AGP_STATUS_CAL_MASK) >> 10), flag(t, PCI_AGP_STATUS_SBA), flag(t, PCI_AGP_STATUS_ITA_COH), flag(t, PCI_AGP_STATUS_GART64), flag(t, PCI_AGP_STATUS_HTRANS), flag(t, PCI_AGP_STATUS_64BIT), flag(t, PCI_AGP_STATUS_FW), flag(t, PCI_AGP_STATUS_AGP3), &rate);
  t = self.l(d, wh + PCI_AGP_COMMAND);
  rate = self.format_agp_rate(t & 7, agp3);
  pf!("\t\tCommand: RQ=%d ArqSz=%d Cal=%d SBA%c AGP%c GART64%c 64bit%c FW%c Rate=%s\n", ((t & PCI_AGP_COMMAND_RQ_MASK) >> 24) + 1, ((t & PCI_AGP_COMMAND_ARQSZ_MASK) >> 13), ((t & PCI_AGP_COMMAND_CAL_MASK) >> 10), flag(t, PCI_AGP_COMMAND_SBA), flag(t, PCI_AGP_COMMAND_AGP), flag(t, PCI_AGP_COMMAND_GART64), flag(t, PCI_AGP_COMMAND_64BIT), flag(t, PCI_AGP_COMMAND_FW), &rate);
}

    pub fn cap_pcix_nobridge(&mut self, d: usize, mut wh: u32)
{
  let mut command: u32 = 0;
  let mut status: u32 = 0;
  let max_outstanding: [u32; 8] = [1, 2, 3, 4, 8, 12, 16, 32];

  pf!("PCI-X non-bridge device\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_PCIX_STATUS, 4)
  {
    return;
  }

  command = self.w(d, wh + PCI_PCIX_COMMAND);
  status = self.l(d, wh + PCI_PCIX_STATUS);
  pf!("\t\tCommand: DPERE%c ERO%c RBC=%d OST=%d\n", flag(command, PCI_PCIX_COMMAND_DPERE), flag(command, PCI_PCIX_COMMAND_ERO), 1 << (9 + ((command & PCI_PCIX_COMMAND_MAX_MEM_READ_BYTE_COUNT) >> 2)), max_outstanding[((command & PCI_PCIX_COMMAND_MAX_OUTSTANDING_SPLIT_TRANS) >> 4) as usize]);
  pf!("\t\tStatus: Dev=%02x:%02x.%d 64bit%c 133MHz%c SCD%c USC%c DC=%s DMMRBC=%u DMOST=%u DMCRS=%u RSCEM%c 266MHz%c 533MHz%c\n", (status & PCI_PCIX_STATUS_BUS) >> 8, (status & PCI_PCIX_STATUS_DEVICE) >> 3, (status & PCI_PCIX_STATUS_FUNCTION), flag(status, PCI_PCIX_STATUS_64BIT), flag(status, PCI_PCIX_STATUS_133MHZ), flag(status, PCI_PCIX_STATUS_SC_DISCARDED), flag(status, PCI_PCIX_STATUS_UNEXPECTED_SC), (if (status & PCI_PCIX_STATUS_DEVICE_COMPLEXITY) != 0 { "bridge" } else { "simple" }), 1 << (9 + ((status & PCI_PCIX_STATUS_DESIGNED_MAX_MEM_READ_BYTE_COUNT) >> 21)), max_outstanding[((status & PCI_PCIX_STATUS_DESIGNED_MAX_OUTSTANDING_SPLIT_TRANS) >> 23) as usize], 1 << (3 + ((status & PCI_PCIX_STATUS_DESIGNED_MAX_CUMULATIVE_READ_SIZE) >> 26)), flag(status, PCI_PCIX_STATUS_RCVD_SC_ERR_MESS), flag(status, PCI_PCIX_STATUS_266MHZ), flag(status, PCI_PCIX_STATUS_533MHZ));
}

    pub fn cap_pcix_bridge(&mut self, d: usize, mut wh: u32)
{
  let sec_clock_freq: [&str; 8] = ["conv", "66MHz", "100MHz", "133MHz", "?4", "?5", "?6", "?7"];
  let mut secstatus: u32 = 0;
  let mut status: u32 = 0; let mut upstcr: u32 = 0; let mut downstcr: u32 = 0;

  pf!("PCI-X bridge device\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_PCIX_BRIDGE_STATUS, 12)
  {
    return;
  }

  secstatus = self.w(d, wh + PCI_PCIX_BRIDGE_SEC_STATUS);
  pf!("\t\tSecondary Status: 64bit%c 133MHz%c SCD%c USC%c SCO%c SRD%c Freq=%s\n", flag(secstatus, PCI_PCIX_BRIDGE_SEC_STATUS_64BIT), flag(secstatus, PCI_PCIX_BRIDGE_SEC_STATUS_133MHZ), flag(secstatus, PCI_PCIX_BRIDGE_SEC_STATUS_SC_DISCARDED), flag(secstatus, PCI_PCIX_BRIDGE_SEC_STATUS_UNEXPECTED_SC), flag(secstatus, PCI_PCIX_BRIDGE_SEC_STATUS_SC_OVERRUN), flag(secstatus, PCI_PCIX_BRIDGE_SEC_STATUS_SPLIT_REQUEST_DELAYED), sec_clock_freq[((secstatus & PCI_PCIX_BRIDGE_SEC_STATUS_CLOCK_FREQ) >> 6) as usize]);
  status = self.l(d, wh + PCI_PCIX_BRIDGE_STATUS);
  pf!("\t\tStatus: Dev=%02x:%02x.%d 64bit%c 133MHz%c SCD%c USC%c SCO%c SRD%c\n", (status & PCI_PCIX_BRIDGE_STATUS_BUS) >> 8, (status & PCI_PCIX_BRIDGE_STATUS_DEVICE) >> 3, (status & PCI_PCIX_BRIDGE_STATUS_FUNCTION), flag(status, PCI_PCIX_BRIDGE_STATUS_64BIT), flag(status, PCI_PCIX_BRIDGE_STATUS_133MHZ), flag(status, PCI_PCIX_BRIDGE_STATUS_SC_DISCARDED), flag(status, PCI_PCIX_BRIDGE_STATUS_UNEXPECTED_SC), flag(status, PCI_PCIX_BRIDGE_STATUS_SC_OVERRUN), flag(status, PCI_PCIX_BRIDGE_STATUS_SPLIT_REQUEST_DELAYED));
  upstcr = self.l(d, wh + PCI_PCIX_BRIDGE_UPSTREAM_SPLIT_TRANS_CTRL);
  pf!("\t\tUpstream: Capacity=%u CommitmentLimit=%u\n", (upstcr & PCI_PCIX_BRIDGE_STR_CAPACITY), (upstcr >> 16) & 0xffff);
  downstcr = self.l(d, wh + PCI_PCIX_BRIDGE_DOWNSTREAM_SPLIT_TRANS_CTRL);
  pf!("\t\tDownstream: Capacity=%u CommitmentLimit=%u\n", (downstcr & PCI_PCIX_BRIDGE_STR_CAPACITY), (downstcr >> 16) & 0xffff);
}

    pub fn cap_pcix(&mut self, d: usize, mut wh: u32)
{
  match self.b(d, PCI_HEADER_TYPE) & 0x7f
    {
      PCI_HEADER_TYPE_NORMAL => {
      self.cap_pcix_nobridge(d, wh);
      }
      PCI_HEADER_TYPE_BRIDGE => {
      self.cap_pcix_bridge(d, wh);
      }
      _ => {}
    }
}

    pub fn ht_link_width(&mut self, mut width: u32) -> &'static str
{
  let widths: [&str; 8] = ["8bit", "16bit", "[2]", "32bit", "2bit", "4bit", "[6]", "N/C"];
  return widths[(width) as usize];
}

    pub fn ht_link_freq(&mut self, mut freq: u32) -> &'static str
{
  let freqs: [&str; 16] = ["200MHz", "300MHz", "400MHz", "500MHz", "600MHz", "800MHz", "1.0GHz", "1.2GHz", "1.4GHz", "1.6GHz", "[a]", "[b]", "[c]", "[d]", "[e]", "Vend"];
  return freqs[(freq) as usize];
}

    pub fn cap_ht_pri(&mut self, d: usize, mut wh: u32, mut cmd: u32)
{
  let mut lctr0: u32 = 0; let mut lcnf0: u32 = 0; let mut lctr1: u32 = 0; let mut lcnf1: u32 = 0; let mut eh: u32 = 0;
  let mut rid: u32 = 0; let mut lfrer0: u32 = 0; let mut lfcap0: u32 = 0; let mut ftr: u32 = 0; let mut lfrer1: u32 = 0; let mut lfcap1: u32 = 0; let mut mbu: u32 = 0; let mut mlu: u32 = 0; let mut bn: u32 = 0;

  pf!("HyperTransport: Slave or Primary Interface\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_HT_PRI_LCTR0, PCI_HT_PRI_SIZEOF - PCI_HT_PRI_LCTR0)
  {
    return;
  }
  rid = self.b(d, wh + PCI_HT_PRI_RID);
  if rid < 0x22 && rid > 0x11
  {
    pf!("\t\t!!! Possibly incomplete decoding\n");
  }

  pf!("\t\tCommand: BaseUnitID=%u UnitCnt=%u MastHost%c DefDir%c", (cmd & PCI_HT_PRI_CMD_BUID), (cmd & PCI_HT_PRI_CMD_UC) >> 5, flag(cmd, PCI_HT_PRI_CMD_MH), flag(cmd, PCI_HT_PRI_CMD_DD));
  if rid >= 0x22
  {
    pf!(" DUL%c", flag(cmd, PCI_HT_PRI_CMD_DUL));
  }
  pf!("\n");

  lctr0 = self.w(d, wh + PCI_HT_PRI_LCTR0);
  pf!("\t\tLink Control 0: CFlE%c CST%c CFE%c <LkFail%c Init%c EOC%c TXO%c <CRCErr=%x", flag(lctr0, PCI_HT_LCTR_CFLE), flag(lctr0, PCI_HT_LCTR_CST), flag(lctr0, PCI_HT_LCTR_CFE), flag(lctr0, PCI_HT_LCTR_LKFAIL), flag(lctr0, PCI_HT_LCTR_INIT), flag(lctr0, PCI_HT_LCTR_EOC), flag(lctr0, PCI_HT_LCTR_TXO), (lctr0 & PCI_HT_LCTR_CRCERR) >> 8);
  if rid >= 0x22
  {
    pf!(" IsocEn%c LSEn%c ExtCTL%c 64b%c", flag(lctr0, PCI_HT_LCTR_ISOCEN), flag(lctr0, PCI_HT_LCTR_LSEN), flag(lctr0, PCI_HT_LCTR_EXTCTL), flag(lctr0, PCI_HT_LCTR_64B));
  }
  pf!("\n");

  lcnf0 = self.w(d, wh + PCI_HT_PRI_LCNF0);
  if rid < 0x22
  {
    pf!("\t\tLink Config 0: MLWI=%s MLWO=%s LWI=%s LWO=%s\n", self.ht_link_width(lcnf0 & PCI_HT_LCNF_MLWI), self.ht_link_width((lcnf0 & PCI_HT_LCNF_MLWO) >> 4), self.ht_link_width((lcnf0 & PCI_HT_LCNF_LWI) >> 8), self.ht_link_width((lcnf0 & PCI_HT_LCNF_LWO) >> 12));
  }
  else
  {
    pf!("\t\tLink Config 0: MLWI=%s DwFcIn%c MLWO=%s DwFcOut%c LWI=%s DwFcInEn%c LWO=%s DwFcOutEn%c\n", self.ht_link_width(lcnf0 & PCI_HT_LCNF_MLWI), flag(lcnf0, PCI_HT_LCNF_DFI), self.ht_link_width((lcnf0 & PCI_HT_LCNF_MLWO) >> 4), flag(lcnf0, PCI_HT_LCNF_DFO), self.ht_link_width((lcnf0 & PCI_HT_LCNF_LWI) >> 8), flag(lcnf0, PCI_HT_LCNF_DFIE), self.ht_link_width((lcnf0 & PCI_HT_LCNF_LWO) >> 12), flag(lcnf0, PCI_HT_LCNF_DFOE));
  }

  lctr1 = self.w(d, wh + PCI_HT_PRI_LCTR1);
  pf!("\t\tLink Control 1: CFlE%c CST%c CFE%c <LkFail%c Init%c EOC%c TXO%c <CRCErr=%x", flag(lctr1, PCI_HT_LCTR_CFLE), flag(lctr1, PCI_HT_LCTR_CST), flag(lctr1, PCI_HT_LCTR_CFE), flag(lctr1, PCI_HT_LCTR_LKFAIL), flag(lctr1, PCI_HT_LCTR_INIT), flag(lctr1, PCI_HT_LCTR_EOC), flag(lctr1, PCI_HT_LCTR_TXO), (lctr1 & PCI_HT_LCTR_CRCERR) >> 8);
  if rid >= 0x22
  {
    pf!(" IsocEn%c LSEn%c ExtCTL%c 64b%c", flag(lctr1, PCI_HT_LCTR_ISOCEN), flag(lctr1, PCI_HT_LCTR_LSEN), flag(lctr1, PCI_HT_LCTR_EXTCTL), flag(lctr1, PCI_HT_LCTR_64B));
  }
  pf!("\n");

  lcnf1 = self.w(d, wh + PCI_HT_PRI_LCNF1);
  if rid < 0x22
  {
    pf!("\t\tLink Config 1: MLWI=%s MLWO=%s LWI=%s LWO=%s\n", self.ht_link_width(lcnf1 & PCI_HT_LCNF_MLWI), self.ht_link_width((lcnf1 & PCI_HT_LCNF_MLWO) >> 4), self.ht_link_width((lcnf1 & PCI_HT_LCNF_LWI) >> 8), self.ht_link_width((lcnf1 & PCI_HT_LCNF_LWO) >> 12));
  }
  else
  {
    pf!("\t\tLink Config 1: MLWI=%s DwFcIn%c MLWO=%s DwFcOut%c LWI=%s DwFcInEn%c LWO=%s DwFcOutEn%c\n", self.ht_link_width(lcnf1 & PCI_HT_LCNF_MLWI), flag(lcnf1, PCI_HT_LCNF_DFI), self.ht_link_width((lcnf1 & PCI_HT_LCNF_MLWO) >> 4), flag(lcnf1, PCI_HT_LCNF_DFO), self.ht_link_width((lcnf1 & PCI_HT_LCNF_LWI) >> 8), flag(lcnf1, PCI_HT_LCNF_DFIE), self.ht_link_width((lcnf1 & PCI_HT_LCNF_LWO) >> 12), flag(lcnf1, PCI_HT_LCNF_DFOE));
  }

  pf!("\t\tRevision ID: %u.%02\n", (rid & PCI_HT_RID_MAJ) >> 5, (rid & PCI_HT_RID_MIN));
  if rid < 0x22
  {
    return;
  }

  lfrer0 = self.b(d, wh + PCI_HT_PRI_LFRER0);
  pf!("\t\tLink Frequency 0: %s\n", self.ht_link_freq(lfrer0 & PCI_HT_LFRER_FREQ));
  pf!("\t\tLink Error 0: <Prot%c <Ovfl%c <EOC%c CTLTm%c\n", flag(lfrer0, PCI_HT_LFRER_PROT), flag(lfrer0, PCI_HT_LFRER_OV), flag(lfrer0, PCI_HT_LFRER_EOC), flag(lfrer0, PCI_HT_LFRER_CTLT));

  lfcap0 = self.b(d, wh + PCI_HT_PRI_LFCAP0);
  pf!("\t\tLink Frequency Capability 0: 200MHz%c 300MHz%c 400MHz%c 500MHz%c 600MHz%c 800MHz%c 1.0GHz%c 1.2GHz%c 1.4GHz%c 1.6GHz%c Vend%c\n", flag(lfcap0, PCI_HT_LFCAP_200), flag(lfcap0, PCI_HT_LFCAP_300), flag(lfcap0, PCI_HT_LFCAP_400), flag(lfcap0, PCI_HT_LFCAP_500), flag(lfcap0, PCI_HT_LFCAP_600), flag(lfcap0, PCI_HT_LFCAP_800), flag(lfcap0, PCI_HT_LFCAP_1000), flag(lfcap0, PCI_HT_LFCAP_1200), flag(lfcap0, PCI_HT_LFCAP_1400), flag(lfcap0, PCI_HT_LFCAP_1600), flag(lfcap0, PCI_HT_LFCAP_VEND));

  ftr = self.b(d, wh + PCI_HT_PRI_FTR);
  pf!("\t\tFeature Capability: IsocFC%c LDTSTOP%c CRCTM%c ECTLT%c 64bA%c UIDRD%c\n", flag(ftr, PCI_HT_FTR_ISOCFC), flag(ftr, PCI_HT_FTR_LDTSTOP), flag(ftr, PCI_HT_FTR_CRCTM), flag(ftr, PCI_HT_FTR_ECTLT), flag(ftr, PCI_HT_FTR_64BA), flag(ftr, PCI_HT_FTR_UIDRD));

  lfrer1 = self.b(d, wh + PCI_HT_PRI_LFRER1);
  pf!("\t\tLink Frequency 1: %s\n", self.ht_link_freq(lfrer1 & PCI_HT_LFRER_FREQ));
  pf!("\t\tLink Error 1: <Prot%c <Ovfl%c <EOC%c CTLTm%c\n", flag(lfrer1, PCI_HT_LFRER_PROT), flag(lfrer1, PCI_HT_LFRER_OV), flag(lfrer1, PCI_HT_LFRER_EOC), flag(lfrer1, PCI_HT_LFRER_CTLT));

  lfcap1 = self.b(d, wh + PCI_HT_PRI_LFCAP1);
  pf!("\t\tLink Frequency Capability 1: 200MHz%c 300MHz%c 400MHz%c 500MHz%c 600MHz%c 800MHz%c 1.0GHz%c 1.2GHz%c 1.4GHz%c 1.6GHz%c Vend%c\n", flag(lfcap1, PCI_HT_LFCAP_200), flag(lfcap1, PCI_HT_LFCAP_300), flag(lfcap1, PCI_HT_LFCAP_400), flag(lfcap1, PCI_HT_LFCAP_500), flag(lfcap1, PCI_HT_LFCAP_600), flag(lfcap1, PCI_HT_LFCAP_800), flag(lfcap1, PCI_HT_LFCAP_1000), flag(lfcap1, PCI_HT_LFCAP_1200), flag(lfcap1, PCI_HT_LFCAP_1400), flag(lfcap1, PCI_HT_LFCAP_1600), flag(lfcap1, PCI_HT_LFCAP_VEND));

  eh = self.w(d, wh + PCI_HT_PRI_EH);
  pf!("\t\tError Handling: PFlE%c OFlE%c PFE%c OFE%c EOCFE%c RFE%c CRCFE%c SERRFE%c CF%c RE%c PNFE%c ONFE%c EOCNFE%c RNFE%c CRCNFE%c SERRNFE%c\n", flag(eh, PCI_HT_EH_PFLE), flag(eh, PCI_HT_EH_OFLE), flag(eh, PCI_HT_EH_PFE), flag(eh, PCI_HT_EH_OFE), flag(eh, PCI_HT_EH_EOCFE), flag(eh, PCI_HT_EH_RFE), flag(eh, PCI_HT_EH_CRCFE), flag(eh, PCI_HT_EH_SERRFE), flag(eh, PCI_HT_EH_CF), flag(eh, PCI_HT_EH_RE), flag(eh, PCI_HT_EH_PNFE), flag(eh, PCI_HT_EH_ONFE), flag(eh, PCI_HT_EH_EOCNFE), flag(eh, PCI_HT_EH_RNFE), flag(eh, PCI_HT_EH_CRCNFE), flag(eh, PCI_HT_EH_SERRNFE));

  mbu = self.b(d, wh + PCI_HT_PRI_MBU);
  mlu = self.b(d, wh + PCI_HT_PRI_MLU);
  pf!("\t\tPrefetchable memory behind bridge Upper: %02x-%02x\n", mbu, mlu);

  bn = self.b(d, wh + PCI_HT_PRI_BN);
  pf!("\t\tBus Number: %02x\n", bn);
}

    pub fn cap_ht_sec(&mut self, d: usize, mut wh: u32, mut cmd: u32)
{
  let mut lctr: u32 = 0; let mut lcnf: u32 = 0; let mut ftr: u32 = 0; let mut eh: u32 = 0;
  let mut rid: u32 = 0; let mut lfrer: u32 = 0; let mut lfcap: u32 = 0; let mut mbu: u32 = 0; let mut mlu: u32 = 0;
  let mut fmt: &str = "";

  pf!("HyperTransport: Host or Secondary Interface\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_HT_SEC_LCTR, PCI_HT_SEC_SIZEOF - PCI_HT_SEC_LCTR)
  {
    return;
  }
  rid = self.b(d, wh + PCI_HT_SEC_RID);
  if rid < 0x22 && rid > 0x11
  {
    pf!("\t\t!!! Possibly incomplete decoding\n");
  }

  if rid >= 0x22
  {
    fmt = "\t\tCommand: WarmRst%c DblEnd%c DevNum=%u ChainSide%c HostHide%c Slave%c <EOCErr%c DUL%c\n";
  }
  else
  {
    fmt = "\t\tCommand: WarmRst%c DblEnd%c\n";
  }
  pf!(fmt, flag(cmd, PCI_HT_SEC_CMD_WR), flag(cmd, PCI_HT_SEC_CMD_DE), (cmd & PCI_HT_SEC_CMD_DN) >> 2, flag(cmd, PCI_HT_SEC_CMD_CS), flag(cmd, PCI_HT_SEC_CMD_HH), flag(cmd, PCI_HT_SEC_CMD_AS), flag(cmd, PCI_HT_SEC_CMD_HIECE), flag(cmd, PCI_HT_SEC_CMD_DUL));
  lctr = self.w(d, wh + PCI_HT_SEC_LCTR);
  if rid >= 0x22
  {
    fmt = "\t\tLink Control: CFlE%c CST%c CFE%c <LkFail%c Init%c EOC%c TXO%c <CRCErr=%x IsocEn%c LSEn%c ExtCTL%c 64b%c\n";
  }
  else
  {
    fmt = "\t\tLink Control: CFlE%c CST%c CFE%c <LkFail%c Init%c EOC%c TXO%c <CRCErr=%x\n";
  }
  pf!(fmt, flag(lctr, PCI_HT_LCTR_CFLE), flag(lctr, PCI_HT_LCTR_CST), flag(lctr, PCI_HT_LCTR_CFE), flag(lctr, PCI_HT_LCTR_LKFAIL), flag(lctr, PCI_HT_LCTR_INIT), flag(lctr, PCI_HT_LCTR_EOC), flag(lctr, PCI_HT_LCTR_TXO), (lctr & PCI_HT_LCTR_CRCERR) >> 8, flag(lctr, PCI_HT_LCTR_ISOCEN), flag(lctr, PCI_HT_LCTR_LSEN), flag(lctr, PCI_HT_LCTR_EXTCTL), flag(lctr, PCI_HT_LCTR_64B));
  lcnf = self.w(d, wh + PCI_HT_SEC_LCNF);
  if rid >= 0x22
  {
    fmt = "\t\tLink Config: MLWI=%1$s DwFcIn%5$c MLWO=%2$s DwFcOut%6$c LWI=%3$s DwFcInEn%7$c LWO=%4$s DwFcOutEn%8$c\n";
  }
  else
  {
    fmt = "\t\tLink Config: MLWI=%s MLWO=%s LWI=%s LWO=%s\n";
  }
  pf!(fmt, self.ht_link_width(lcnf & PCI_HT_LCNF_MLWI), self.ht_link_width((lcnf & PCI_HT_LCNF_MLWO) >> 4), self.ht_link_width((lcnf & PCI_HT_LCNF_LWI) >> 8), self.ht_link_width((lcnf & PCI_HT_LCNF_LWO) >> 12), flag(lcnf, PCI_HT_LCNF_DFI), flag(lcnf, PCI_HT_LCNF_DFO), flag(lcnf, PCI_HT_LCNF_DFIE), flag(lcnf, PCI_HT_LCNF_DFOE));
  pf!("\t\tRevision ID: %u.%02\n", (rid & PCI_HT_RID_MAJ) >> 5, (rid & PCI_HT_RID_MIN));
  if rid < 0x22
  {
    return;
  }
  lfrer = self.b(d, wh + PCI_HT_SEC_LFRER);
  pf!("\t\tLink Frequency: %s\n", self.ht_link_freq(lfrer & PCI_HT_LFRER_FREQ));
  pf!("\t\tLink Error: <Prot%c <Ovfl%c <EOC%c CTLTm%c\n", flag(lfrer, PCI_HT_LFRER_PROT), flag(lfrer, PCI_HT_LFRER_OV), flag(lfrer, PCI_HT_LFRER_EOC), flag(lfrer, PCI_HT_LFRER_CTLT));
  lfcap = self.b(d, wh + PCI_HT_SEC_LFCAP);
  pf!("\t\tLink Frequency Capability: 200MHz%c 300MHz%c 400MHz%c 500MHz%c 600MHz%c 800MHz%c 1.0GHz%c 1.2GHz%c 1.4GHz%c 1.6GHz%c Vend%c\n", flag(lfcap, PCI_HT_LFCAP_200), flag(lfcap, PCI_HT_LFCAP_300), flag(lfcap, PCI_HT_LFCAP_400), flag(lfcap, PCI_HT_LFCAP_500), flag(lfcap, PCI_HT_LFCAP_600), flag(lfcap, PCI_HT_LFCAP_800), flag(lfcap, PCI_HT_LFCAP_1000), flag(lfcap, PCI_HT_LFCAP_1200), flag(lfcap, PCI_HT_LFCAP_1400), flag(lfcap, PCI_HT_LFCAP_1600), flag(lfcap, PCI_HT_LFCAP_VEND));
  ftr = self.w(d, wh + PCI_HT_SEC_FTR);
  pf!("\t\tFeature Capability: IsocFC%c LDTSTOP%c CRCTM%c ECTLT%c 64bA%c UIDRD%c ExtRS%c UCnfE%c\n", flag(ftr, PCI_HT_FTR_ISOCFC), flag(ftr, PCI_HT_FTR_LDTSTOP), flag(ftr, PCI_HT_FTR_CRCTM), flag(ftr, PCI_HT_FTR_ECTLT), flag(ftr, PCI_HT_FTR_64BA), flag(ftr, PCI_HT_FTR_UIDRD), flag(ftr, PCI_HT_SEC_FTR_EXTRS), flag(ftr, PCI_HT_SEC_FTR_UCNFE));
  if (ftr & PCI_HT_SEC_FTR_EXTRS) != 0
    {
      eh = self.w(d, wh + PCI_HT_SEC_EH);
      pf!("\t\tError Handling: PFlE%c OFlE%c PFE%c OFE%c EOCFE%c RFE%c CRCFE%c SERRFE%c CF%c RE%c PNFE%c ONFE%c EOCNFE%c RNFE%c CRCNFE%c SERRNFE%c\n", flag(eh, PCI_HT_EH_PFLE), flag(eh, PCI_HT_EH_OFLE), flag(eh, PCI_HT_EH_PFE), flag(eh, PCI_HT_EH_OFE), flag(eh, PCI_HT_EH_EOCFE), flag(eh, PCI_HT_EH_RFE), flag(eh, PCI_HT_EH_CRCFE), flag(eh, PCI_HT_EH_SERRFE), flag(eh, PCI_HT_EH_CF), flag(eh, PCI_HT_EH_RE), flag(eh, PCI_HT_EH_PNFE), flag(eh, PCI_HT_EH_ONFE), flag(eh, PCI_HT_EH_EOCNFE), flag(eh, PCI_HT_EH_RNFE), flag(eh, PCI_HT_EH_CRCNFE), flag(eh, PCI_HT_EH_SERRNFE));
      mbu = self.b(d, wh + PCI_HT_SEC_MBU);
      mlu = self.b(d, wh + PCI_HT_SEC_MLU);
      pf!("\t\tPrefetchable memory behind bridge Upper: %02x-%02x\n", mbu, mlu);
    }
}

    pub fn cap_ht(&mut self, d: usize, mut wh: u32, mut cmd: u32)
{
  let mut typ: u32 = 0;

  match cmd & PCI_HT_CMD_TYP_HI
    {
      PCI_HT_CMD_TYP_HI_PRI => {
      self.cap_ht_pri(d, wh, cmd);
      return;
      } // FALLTHROUGH?
      PCI_HT_CMD_TYP_HI_SEC => {
      self.cap_ht_sec(d, wh, cmd);
      return;
      }
      _ => {}
    }

  typ = cmd & PCI_HT_CMD_TYP;
  match typ
    {
      PCI_HT_CMD_TYP_SW => {
      pf!("HyperTransport: Switch\n");
      }
      PCI_HT_CMD_TYP_IDC => {
      pf!("HyperTransport: Interrupt Discovery and Configuration\n");
      }
      PCI_HT_CMD_TYP_RID => {
      pf!("HyperTransport: Revision ID: %u.%02\n", (cmd & PCI_HT_RID_MAJ) >> 5, (cmd & PCI_HT_RID_MIN));
      }
      PCI_HT_CMD_TYP_UIDC => {
      pf!("HyperTransport: UnitID Clumping\n");
      }
      PCI_HT_CMD_TYP_ECSA => {
      pf!("HyperTransport: Extended Configuration Space Access\n");
      }
      PCI_HT_CMD_TYP_AM => {
      pf!("HyperTransport: Address Mapping\n");
      }
      PCI_HT_CMD_TYP_MSIM => {
      pf!("HyperTransport: MSI Mapping Enable%c Fixed%c\n", flag(cmd, PCI_HT_MSIM_CMD_EN), flag(cmd, PCI_HT_MSIM_CMD_FIXD));
      if self.verbose >= 2 && (cmd & PCI_HT_MSIM_CMD_FIXD) == 0
	{
	  let mut offl: u32 = 0; let mut offh: u32 = 0;
	  if self.config_fetch(d, wh + PCI_HT_MSIM_ADDR_LO, 8)
	  {
	  offl = self.l(d, wh + PCI_HT_MSIM_ADDR_LO);
	  offh = self.l(d, wh + PCI_HT_MSIM_ADDR_HI);
	  pf!("\t\tMapping Address Base: %016llx\n", ((offh as u64) << 32) | (offl & !0xfffff) as u64);
	  }
	}
      }
      PCI_HT_CMD_TYP_DR => {
      pf!("HyperTransport: DirectRoute\n");
      }
      PCI_HT_CMD_TYP_VCS => {
      pf!("HyperTransport: VCSet\n");
      }
      PCI_HT_CMD_TYP_RM => {
      pf!("HyperTransport: Retry Mode\n");
      }
      PCI_HT_CMD_TYP_X86 => {
      pf!("HyperTransport: X86 (reserved)\n");
      }
      _ => {
      pf!("HyperTransport: #%02x\n", typ >> 11);
      }
    }
}

    pub fn cap_msi(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  let mut is64: u32 = 0;
  let mut t: u32 = 0;
  let mut w: u32 = 0;

  pf!("MSI: Enable%c Count=%d/%d Maskable%c 64bit%c\n", flag(cap, PCI_MSI_FLAGS_ENABLE), 1 << ((cap & PCI_MSI_FLAGS_QSIZE) >> 4), 1 << ((cap & PCI_MSI_FLAGS_QMASK) >> 1), flag(cap, PCI_MSI_FLAGS_MASK_BIT), flag(cap, PCI_MSI_FLAGS_64BIT));
  if self.verbose < 2
  {
    return;
  }
  is64 = cap & PCI_MSI_FLAGS_64BIT;
  if !self.config_fetch(d, wh + PCI_MSI_ADDRESS_LO, (if (is64) != 0 { PCI_MSI_DATA_64 } else { PCI_MSI_DATA_32 }) + 2 - PCI_MSI_ADDRESS_LO)
  {
    return;
  }
  pf!("\t\tAddress: ");
  if (is64) != 0
    {
      t = self.l(d, wh + PCI_MSI_ADDRESS_HI);
      w = self.w(d, wh + PCI_MSI_DATA_64);
      pf!("%08x", t);
    }
  else
  {
    w = self.w(d, wh + PCI_MSI_DATA_32);
  }
  t = self.l(d, wh + PCI_MSI_ADDRESS_LO);
  pf!("%08x  Data: %04x\n", t, w);
  if (cap & PCI_MSI_FLAGS_MASK_BIT) != 0
    {
      let mut mask: u32 = 0; let mut pending: u32 = 0;

      if (is64) != 0
	{
	  if !self.config_fetch(d, wh + PCI_MSI_MASK_BIT_64, 8)
	  {
	    return;
	  }
	  mask = self.l(d, wh + PCI_MSI_MASK_BIT_64);
	  pending = self.l(d, wh + PCI_MSI_PENDING_64);
	}
      else
        {
	  if !self.config_fetch(d, wh + PCI_MSI_MASK_BIT_32, 8)
	  {
	    return;
	  }
	  mask = self.l(d, wh + PCI_MSI_MASK_BIT_32);
	  pending = self.l(d, wh + PCI_MSI_PENDING_32);
	}
      pf!("\t\tMasking: %08x  Pending: %08x\n", mask, pending);
    }
}

    pub fn exp_downstream_port(&mut self, mut typ: u32) -> bool
{
  typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_DOWNSTREAM || typ == PCI_EXP_TYPE_PCIE_BRIDGE
}

    pub fn show_power_limit(&mut self, mut value: u32, mut scale: u32)
{
  let scales: [f64; 4] = [1.0, 0.1, 0.01, 0.001];

  if scale == 0 && value == 0xFF
    {
      pf!(">600W");
      return;
    }

  if scale == 0 && value >= 0xF0 && value <= 0xFE
  {
    value = 250 + 25 * (value - 0xF0);
  }

  pf!("%gW", value as f64 * scales[scale as usize]);
}

    pub fn latency_l0s(&mut self, mut value: u32) -> &'static str
{
  let latencies: &[&str] = &["<64ns", "<128ns", "<256ns", "<512ns", "<1us", "<2us", "<4us", "unlimited"];
  return latencies[(value) as usize];
}

    pub fn latency_l1(&mut self, mut value: u32) -> &'static str
{
  let latencies: &[&str] = &["<1us", "<2us", "<4us", "<8us", "<16us", "<32us", "<64us", "unlimited"];
  return latencies[(value) as usize];
}

    pub fn cap_express_dev(&mut self, d: usize, mut wh: u32, mut typ: u32)
{
  let mut t: u32 = 0;
  let mut w: u32 = 0;

  t = self.l(d, wh + PCI_EXP_DEVCAP);
  pf!("\t\tDevCap:\tMaxPayload %d bytes, PhantFunc %d", 128 << (t & PCI_EXP_DEVCAP_PAYLOAD), (1 << ((t & PCI_EXP_DEVCAP_PHANTOM) >> 3)) - 1);
  if (typ == PCI_EXP_TYPE_ENDPOINT) || (typ == PCI_EXP_TYPE_LEG_END)
  {
    pf!(", Latency L0s %s, L1 %s", self.latency_l0s((t & PCI_EXP_DEVCAP_L0S) >> 6), self.latency_l1((t & PCI_EXP_DEVCAP_L1) >> 9));
  }
  pf!("\n");
  pf!("\t\t\tExtTag%c", flag(t, PCI_EXP_DEVCAP_EXT_TAG));
  if (typ == PCI_EXP_TYPE_ENDPOINT) || (typ == PCI_EXP_TYPE_LEG_END) || (typ == PCI_EXP_TYPE_UPSTREAM) || (typ == PCI_EXP_TYPE_PCI_BRIDGE)
  {
    pf!(" AttnBtn%c AttnInd%c PwrInd%c", flag(t, PCI_EXP_DEVCAP_ATN_BUT), flag(t, PCI_EXP_DEVCAP_ATN_IND), flag(t, PCI_EXP_DEVCAP_PWR_IND));
  }
  pf!(" RBE%c", flag(t, PCI_EXP_DEVCAP_RBE));
  if (typ == PCI_EXP_TYPE_ENDPOINT) || (typ == PCI_EXP_TYPE_LEG_END) || (typ == PCI_EXP_TYPE_ROOT_INT_EP)
  {
    pf!(" FLReset%c", flag(t, PCI_EXP_DEVCAP_FLRESET));
  }
  if (typ == PCI_EXP_TYPE_ENDPOINT) || (typ == PCI_EXP_TYPE_UPSTREAM) || (typ == PCI_EXP_TYPE_PCI_BRIDGE)
    {
      pf!(" SlotPowerLimit ");
      self.show_power_limit((t & PCI_EXP_DEVCAP_PWR_VAL) >> 18, (t & PCI_EXP_DEVCAP_PWR_SCL) >> 26);
    }
  pf!(" TEE-IO%c", flag(t, PCI_EXP_DEVCAP_TEE_IO));
  pf!("\n");

  w = self.w(d, wh + PCI_EXP_DEVCTL);
  pf!("\t\tDevCtl:\tCorrErr%c NonFatalErr%c FatalErr%c UnsupReq%c\n", flag(w, PCI_EXP_DEVCTL_CERE), flag(w, PCI_EXP_DEVCTL_NFERE), flag(w, PCI_EXP_DEVCTL_FERE), flag(w, PCI_EXP_DEVCTL_URRE));
  pf!("\t\t\tRlxdOrd%c ExtTag%c PhantFunc%c AuxPwr%c NoSnoop%c", flag(w, PCI_EXP_DEVCTL_RELAXED), flag(w, PCI_EXP_DEVCTL_EXT_TAG), flag(w, PCI_EXP_DEVCTL_PHANTOM), flag(w, PCI_EXP_DEVCTL_AUX_PME), flag(w, PCI_EXP_DEVCTL_NOSNOOP));
  if typ == PCI_EXP_TYPE_PCI_BRIDGE
  {
    pf!(" BrConfRtry%c", flag(w, PCI_EXP_DEVCTL_BCRE));
  }
  if ((typ == PCI_EXP_TYPE_ENDPOINT) || (typ == PCI_EXP_TYPE_LEG_END) || (typ == PCI_EXP_TYPE_ROOT_INT_EP)) && (t & PCI_EXP_DEVCAP_FLRESET) != 0
  {
    pf!(" FLReset%c", flag(w, PCI_EXP_DEVCTL_FLRESET));
  }
  pf!("\n\t\t\tMaxPayload %d bytes, MaxReadReq %d bytes\n", 128 << ((w & PCI_EXP_DEVCTL_PAYLOAD) >> 5), 128 << ((w & PCI_EXP_DEVCTL_READRQ) >> 12));

  w = self.w(d, wh + PCI_EXP_DEVSTA);
  pf!("\t\tDevSta:\tCorrErr%c NonFatalErr%c FatalErr%c UnsupReq%c AuxPwr%c TransPend%c\n", flag(w, PCI_EXP_DEVSTA_CED), flag(w, PCI_EXP_DEVSTA_NFED), flag(w, PCI_EXP_DEVSTA_FED), flag(w, PCI_EXP_DEVSTA_URD), flag(w, PCI_EXP_DEVSTA_AUXPD), flag(w, PCI_EXP_DEVSTA_TRPND));
}

    pub fn link_speed(&mut self, mut speed: u32) -> &'static str
{
  match speed
    {
      1 => {
	return "2.5GT/s";
      } // FALLTHROUGH?
      2 => {
	return "5GT/s";
      } // FALLTHROUGH?
      3 => {
	return "8GT/s";
      } // FALLTHROUGH?
      4 => {
        return "16GT/s";
      } // FALLTHROUGH?
      5 => {
        return "32GT/s";
      } // FALLTHROUGH?
      6 => {
        return "64GT/s";
      } // FALLTHROUGH?
      _ => {
	return "unknown";
      }
    }
}

    pub fn link_compare(&mut self, mut typ: u32, mut sta: u32, mut cap: u32) -> &'static str
{
  if sta > cap
  {
    return " (overdriven)";
  }
  if sta == cap
  {
    return "";
  }
  if (typ == PCI_EXP_TYPE_ROOT_PORT) || (typ == PCI_EXP_TYPE_DOWNSTREAM) || (typ == PCI_EXP_TYPE_PCIE_BRIDGE)
  {
    return "";
  }
  return " (downgraded)";
}

    pub fn aspm_support(&mut self, mut code: u32) -> &'static str
{
  match code
    {
      0 => {
        return "not supported";
      } // FALLTHROUGH?
      1 => {
	return "L0s";
      } // FALLTHROUGH?
      2 => {
	return "L1";
      } // FALLTHROUGH?
      3 => {
	return "L0s L1";
      } // FALLTHROUGH?
      _ => {
	return "unknown";
      }
    }
}

    pub fn aspm_enabled(&mut self, mut code: u32) -> &'static str
{
  let desc: &[&str] = &["Disabled", "L0s Enabled", "L1 Enabled", "L0s L1 Enabled"];
  return desc[(code) as usize];
}

    pub fn cap_express_link(&mut self, d: usize, mut wh: u32, mut typ: u32)
{
  let mut t: u32 = 0; let mut aspm: u32 = 0; let mut cap_speed: u32 = 0; let mut cap_width: u32 = 0; let mut sta_speed: u32 = 0; let mut sta_width: u32 = 0;
  let mut w: u32 = 0;

  t = self.l(d, wh + PCI_EXP_LNKCAP);
  aspm = (t & PCI_EXP_LNKCAP_ASPM) >> 10;
  cap_speed = t & PCI_EXP_LNKCAP_SPEED;
  cap_width = (t & PCI_EXP_LNKCAP_WIDTH) >> 4;
  pf!("\t\tLnkCap:\tPort #%d, Speed %s, Width x%d, ASPM %s", t >> 24, self.link_speed(cap_speed), cap_width, self.aspm_support(aspm));
  if (aspm) != 0
    {
      pf!(", Exit Latency ");
      if (aspm & 1) != 0
      {
	pf!("L0s %s", self.latency_l0s((t & PCI_EXP_LNKCAP_L0S) >> 12));
      }
      if (aspm & 2) != 0
      {
	pf!("%sL1 %s", if (aspm & 1) != 0 { ", " } else { "" }, self.latency_l1((t & PCI_EXP_LNKCAP_L1) >> 15));
      }
    }
  pf!("\n");
  pf!("\t\t\tClockPM%c Surprise%c LLActRep%c BwNot%c ASPMOptComp%c\n", flag(t, PCI_EXP_LNKCAP_CLOCKPM), flag(t, PCI_EXP_LNKCAP_SURPRISE), flag(t, PCI_EXP_LNKCAP_DLLA), flag(t, PCI_EXP_LNKCAP_LBNC), flag(t, PCI_EXP_LNKCAP_AOC));

  w = self.w(d, wh + PCI_EXP_LNKCTL);
  pf!("\t\tLnkCtl:\tASPM %s;", self.aspm_enabled(w & PCI_EXP_LNKCTL_ASPM));
  if (typ == PCI_EXP_TYPE_ROOT_PORT) || (typ == PCI_EXP_TYPE_ENDPOINT) || (typ == PCI_EXP_TYPE_LEG_END) || (typ == PCI_EXP_TYPE_PCI_BRIDGE)
  {
    pf!(" RCB %d bytes,", if (w & PCI_EXP_LNKCTL_RCB) != 0 { 128 } else { 64 });
  }
  pf!(" LnkDisable%c CommClk%c\n\t\t\tExtSynch%c ClockPM%c AutWidDis%c BWInt%c AutBWInt%c FltModeDis%c\n", flag(w, PCI_EXP_LNKCTL_DISABLE), flag(w, PCI_EXP_LNKCTL_CLOCK), flag(w, PCI_EXP_LNKCTL_XSYNCH), flag(w, PCI_EXP_LNKCTL_CLOCKPM), flag(w, PCI_EXP_LNKCTL_HWAUTWD), flag(w, PCI_EXP_LNKCTL_BWMIE), flag(w, PCI_EXP_LNKCTL_AUTBWIE), flag(w, PCI_EXP_LNKCTL_FLIT_MODE_DIS));

  w = self.w(d, wh + PCI_EXP_LNKSTA);
  sta_speed = w & PCI_EXP_LNKSTA_SPEED;
  sta_width = (w & PCI_EXP_LNKSTA_WIDTH) >> 4;
  pf!("\t\tLnkSta:\tSpeed %s%s, Width x%d%s\n", self.link_speed(sta_speed), self.link_compare(typ, sta_speed, cap_speed), sta_width, self.link_compare(typ, sta_width, cap_width));
  pf!("\t\t\tTrErr%c Train%c SlotClk%c DLActive%c BWMgmt%c ABWMgmt%c\n", flag(w, PCI_EXP_LNKSTA_TR_ERR), flag(w, PCI_EXP_LNKSTA_TRAIN), flag(w, PCI_EXP_LNKSTA_SL_CLK), flag(w, PCI_EXP_LNKSTA_DL_ACT), flag(w, PCI_EXP_LNKSTA_BWMGMT), flag(w, PCI_EXP_LNKSTA_AUTBW));
}

    pub fn indicator(&mut self, mut code: u32) -> &'static str
{
  let names: &[&str] = &["Unknown", "On", "Blink", "Off"];
  return names[(code) as usize];
}

    pub fn cap_express_slot(&mut self, d: usize, mut wh: u32)
{
  let mut t: u32 = 0;
  let mut w: u32 = 0;

  t = self.l(d, wh + PCI_EXP_SLTCAP);
  pf!("\t\tSltCap:\tAttnBtn%c PwrCtrl%c MRL%c AttnInd%c PwrInd%c HotPlug%c Surprise%c\n", flag(t, PCI_EXP_SLTCAP_ATNB), flag(t, PCI_EXP_SLTCAP_PWRC), flag(t, PCI_EXP_SLTCAP_MRL), flag(t, PCI_EXP_SLTCAP_ATNI), flag(t, PCI_EXP_SLTCAP_PWRI), flag(t, PCI_EXP_SLTCAP_HPC), flag(t, PCI_EXP_SLTCAP_HPS));
  pf!("\t\t\tSlot #%d, PowerLimit ", (t & PCI_EXP_SLTCAP_PSN) >> 19);
  self.show_power_limit((t & PCI_EXP_SLTCAP_PWR_VAL) >> 7, (t & PCI_EXP_SLTCAP_PWR_SCL) >> 15);
  pf!("; Interlock%c NoCompl%c\n", flag(t, PCI_EXP_SLTCAP_INTERLOCK), flag(t, PCI_EXP_SLTCAP_NOCMDCOMP));

  w = self.w(d, wh + PCI_EXP_SLTCTL);
  pf!("\t\tSltCtl:\tEnable: AttnBtn%c PwrFlt%c MRL%c PresDet%c CmdCplt%c HPIrq%c LinkChg%c\n", flag(w, PCI_EXP_SLTCTL_ATNB), flag(w, PCI_EXP_SLTCTL_PWRF), flag(w, PCI_EXP_SLTCTL_MRLS), flag(w, PCI_EXP_SLTCTL_PRSD), flag(w, PCI_EXP_SLTCTL_CMDC), flag(w, PCI_EXP_SLTCTL_HPIE), flag(w, PCI_EXP_SLTCTL_LLCHG));
  pf!("\t\t\tControl: AttnInd %s, PwrInd %s, Power%c Interlock%c\n", self.indicator((w & PCI_EXP_SLTCTL_ATNI) >> 6), self.indicator((w & PCI_EXP_SLTCTL_PWRI) >> 8), flag(w, PCI_EXP_SLTCTL_PWRC), flag(w, PCI_EXP_SLTCTL_INTERLOCK));

  w = self.w(d, wh + PCI_EXP_SLTSTA);
  pf!("\t\tSltSta:\tStatus: AttnBtn%c PowerFlt%c MRL%c CmdCplt%c PresDet%c Interlock%c\n", flag(w, PCI_EXP_SLTSTA_ATNB), flag(w, PCI_EXP_SLTSTA_PWRF), flag(w, PCI_EXP_SLTSTA_MRL_ST), flag(w, PCI_EXP_SLTSTA_CMDC), flag(w, PCI_EXP_SLTSTA_PRES), flag(w, PCI_EXP_SLTSTA_INTERLOCK));
  pf!("\t\t\tChanged: MRL%c PresDet%c LinkState%c\n", flag(w, PCI_EXP_SLTSTA_MRLS), flag(w, PCI_EXP_SLTSTA_PRSD), flag(w, PCI_EXP_SLTSTA_LLCHG));
}

    pub fn cap_express_root(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;

  w = self.w(d, wh + PCI_EXP_RTCAP);
  pf!("\t\tRootCap: CRSVisible%c\n", flag(w, PCI_EXP_RTCAP_CRSVIS));

  w = self.w(d, wh + PCI_EXP_RTCTL);
  pf!("\t\tRootCtl: ErrCorrectable%c ErrNon-Fatal%c ErrFatal%c PMEIntEna%c CRSVisible%c\n", flag(w, PCI_EXP_RTCTL_SECEE), flag(w, PCI_EXP_RTCTL_SENFEE), flag(w, PCI_EXP_RTCTL_SEFEE), flag(w, PCI_EXP_RTCTL_PMEIE), flag(w, PCI_EXP_RTCTL_CRSVIS));

  w = self.l(d, wh + PCI_EXP_RTSTA);
  pf!("\t\tRootSta: PME ReqID %04x, PMEStatus%c PMEPending%c\n", w & PCI_EXP_RTSTA_PME_REQID, flag(w, PCI_EXP_RTSTA_PME_STATUS), flag(w, PCI_EXP_RTSTA_PME_PENDING));
}

    pub fn cap_express_dev2_timeout_range(&mut self, mut typ: u32) -> &'static str
{
  
  match typ
    {
      0 => {
	return "Not Supported";
      } // FALLTHROUGH?
      1 => {
	return "Range A";
      } // FALLTHROUGH?
      2 => {
	return "Range B";
      } // FALLTHROUGH?
      3 => {
	return "Range AB";
      } // FALLTHROUGH?
      6 => {
	return "Range BC";
      } // FALLTHROUGH?
      7 => {
	return "Range ABC";
      } // FALLTHROUGH?
      14 => {
	return "Range BCD";
      } // FALLTHROUGH?
      15 => {
	return "Range ABCD";
      } // FALLTHROUGH?
      _ => {
	return "Unknown";
      }
    }
}

    pub fn cap_express_dev2_timeout_value(&mut self, mut typ: u32) -> &'static str
{
  
  match typ
    {
      0 => {
	return "50us to 50ms";
      } // FALLTHROUGH?
      1 => {
	return "50us to 100us";
      } // FALLTHROUGH?
      2 => {
	return "1ms to 10ms";
      } // FALLTHROUGH?
      5 => {
	return "16ms to 55ms";
      } // FALLTHROUGH?
      6 => {
	return "65ms to 210ms";
      } // FALLTHROUGH?
      9 => {
	return "260ms to 900ms";
      } // FALLTHROUGH?
      10 => {
	return "1s to 3.5s";
      } // FALLTHROUGH?
      13 => {
	return "4s to 13s";
      } // FALLTHROUGH?
      14 => {
	return "17s to 64s";
      } // FALLTHROUGH?
      _ => {
	return "Unknown";
      }
    }
}

    pub fn cap_express_devcap2_obff(&mut self, mut obff: u32) -> &'static str
{
  match obff
    {
      1 => {
        return "Via message";
      } // FALLTHROUGH?
      2 => {
        return "Via WAKE#";
      } // FALLTHROUGH?
      3 => {
        return "Via message/WAKE#";
      } // FALLTHROUGH?
      _ => {
        return "Not Supported";
      }
    }
}

    pub fn cap_express_devcap2_epr(&mut self, mut epr: u32) -> &'static str
{
  match epr
    {
      1 => {
        return "Dev Specific";
      } // FALLTHROUGH?
      2 => {
        return "Form Factor Dev Specific";
      } // FALLTHROUGH?
      3 => {
        return "Reserved";
      } // FALLTHROUGH?
      _ => {
        return "Not Supported";
      }
    }
}

    pub fn cap_express_devcap2_lncls(&mut self, mut lncls: u32) -> &'static str
{
  match lncls
    {
      1 => {
        return "64byte cachelines";
      } // FALLTHROUGH?
      2 => {
        return "128byte cachelines";
      } // FALLTHROUGH?
      3 => {
        return "Reserved";
      } // FALLTHROUGH?
      _ => {
        return "Not Supported";
      }
    }
}

    pub fn cap_express_devcap2_tphcomp(&mut self, mut tph: u32) -> &'static str
{
  match tph
    {
      1 => {
        return "TPHComp+ ExtTPHComp-";
      } // FALLTHROUGH?
      2 => {
        return "";
      } // FALLTHROUGH?
      3 => {
        return "TPHComp+ ExtTPHComp+";
      } // FALLTHROUGH?
      _ => {
        return "TPHComp- ExtTPHComp-";
      }
    }
}

    pub fn cap_express_devctl2_obff(&mut self, mut obff: u32) -> &'static str
{
  match obff
    {
      0 => {
        return "Disabled";
      } // FALLTHROUGH?
      1 => {
        return "Via message A";
      } // FALLTHROUGH?
      2 => {
        return "Via message B";
      } // FALLTHROUGH?
      3 => {
        return "Via WAKE#";
      } // FALLTHROUGH?
      _ => {
        return "Unknown";
      }
    }
}

    pub fn device_has_memory_space_bar(&mut self, d: usize) -> u32
{
  // p = devs[d]
  let mut i: u32 = 0; let mut found: u32 = 0;

  for i in 0..6
  {
    if (self.devs[d].base_addr[i as usize]) != 0 || (self.devs[d].size[i as usize]) != 0
      {
        if (self.devs[d].base_addr[i as usize] & PCI_BASE_ADDRESS_SPACE_IO as u64) == 0
          {
            found = 1;
            break;
          }
      }
  }
  return found;
}

    pub fn cap_express_dev2(&mut self, d: usize, mut wh: u32, mut typ: u32)
{
  let mut l: u32 = 0;
  let mut w: u32 = 0;
  let mut has_mem_bar: u32 = self.device_has_memory_space_bar(d);
  l = self.l(d, wh + PCI_EXP_DEVCAP2);
  pf!("\t\tDevCap2: Completion Timeout: %s, TimeoutDis%c NROPrPrP%c LTR%c", self.cap_express_dev2_timeout_range(PCI_EXP_DEVCAP2_TIMEOUT_RANGE(l)), flag(l, PCI_EXP_DEVCAP2_TIMEOUT_DIS), flag(l, PCI_EXP_DEVCAP2_NROPRPRP), flag(l, PCI_EXP_DEVCAP2_LTR));
  pf!("\n\t\t\t 10BitTagComp%c 10BitTagReq%c OBFF %s, ExtFmt%c EETLPPrefix%c", flag(l, PCI_EXP_DEVCAP2_10BIT_TAG_COMP), flag(l, PCI_EXP_DEVCAP2_10BIT_TAG_REQ), self.cap_express_devcap2_obff(PCI_EXP_DEVCAP2_OBFF(l)), flag(l, PCI_EXP_DEVCAP2_EXTFMT), flag(l, PCI_EXP_DEVCAP2_EE_TLP));

  if PCI_EXP_DEVCAP2_EE_TLP == (l & PCI_EXP_DEVCAP2_EE_TLP)
    {
      pf!(", MaxEETLPPrefixes %d", if (PCI_EXP_DEVCAP2_MEE_TLP(l)) != 0 { PCI_EXP_DEVCAP2_MEE_TLP(l) } else { 4 });
    }

  pf!("\n\t\t\t EmergencyPowerReduction %s, EmergencyPowerReductionInit%c", self.cap_express_devcap2_epr(PCI_EXP_DEVCAP2_EPR(l)), flag(l, PCI_EXP_DEVCAP2_EPR_INIT));
  pf!("\n\t\t\t FRS%c", flag(l, PCI_EXP_DEVCAP2_FRS));

  if typ == PCI_EXP_TYPE_ROOT_PORT
  {
    pf!(" LN System CLS %s,", self.cap_express_devcap2_lncls(PCI_EXP_DEVCAP2_LN_CLS(l)));
  }

  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_ENDPOINT
  {
    pf!(" %s", self.cap_express_devcap2_tphcomp(PCI_EXP_DEVCAP2_TPH_COMP(l)));
  }

  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_DOWNSTREAM
  {
    pf!(" ARIFwd%c\n", flag(l, PCI_EXP_DEVCAP2_ARI));
  }
  else
  {
    pf!("\n");
  }
  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_UPSTREAM || typ == PCI_EXP_TYPE_DOWNSTREAM || (has_mem_bar) != 0
    {
       pf!("\t\t\t AtomicOpsCap:");
       if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_UPSTREAM || typ == PCI_EXP_TYPE_DOWNSTREAM
       {
         pf!(" Routing%c", flag(l, PCI_EXP_DEVCAP2_ATOMICOP_ROUTING));
       }
       if typ == PCI_EXP_TYPE_ROOT_PORT || (has_mem_bar) != 0
       {
         pf!(" 32bit%c 64bit%c 128bitCAS%c", flag(l, PCI_EXP_DEVCAP2_32BIT_ATOMICOP_COMP), flag(l, PCI_EXP_DEVCAP2_64BIT_ATOMICOP_COMP), flag(l, PCI_EXP_DEVCAP2_128BIT_CAS_COMP));
       }
       pf!("\n");
    }

  w = self.w(d, wh + PCI_EXP_DEVCTL2);
  pf!("\t\tDevCtl2: Completion Timeout: %s, TimeoutDis%c", self.cap_express_dev2_timeout_value(PCI_EXP_DEVCTL2_TIMEOUT_VALUE(w)), flag(w, PCI_EXP_DEVCTL2_TIMEOUT_DIS));
  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_DOWNSTREAM
  {
    pf!(" ARIFwd%c\n", flag(w, PCI_EXP_DEVCTL2_ARI));
  }
  else
  {
    pf!("\n");
  }
  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_UPSTREAM || typ == PCI_EXP_TYPE_DOWNSTREAM || typ == PCI_EXP_TYPE_ENDPOINT || typ == PCI_EXP_TYPE_ROOT_INT_EP || typ == PCI_EXP_TYPE_LEG_END
    {
      pf!("\t\t\t AtomicOpsCtl:");
      if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_ENDPOINT || typ == PCI_EXP_TYPE_ROOT_INT_EP || typ == PCI_EXP_TYPE_LEG_END
      {
        pf!(" ReqEn%c", flag(w, PCI_EXP_DEVCTL2_ATOMICOP_REQUESTER_EN));
      }
      if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_UPSTREAM || typ == PCI_EXP_TYPE_DOWNSTREAM
      {
        pf!(" EgressBlck%c", flag(w, PCI_EXP_DEVCTL2_ATOMICOP_EGRESS_BLOCK));
      }
      pf!("\n");
    }
  pf!("\t\t\t IDOReq%c IDOCompl%c LTR%c EmergencyPowerReductionReq%c\n", flag(w, PCI_EXP_DEVCTL2_IDO_REQ_EN), flag(w, PCI_EXP_DEVCTL2_IDO_CMP_EN), flag(w, PCI_EXP_DEVCTL2_LTR), flag(w, PCI_EXP_DEVCTL2_EPR_REQ));
  pf!("\t\t\t 10BitTagReq%c OBFF %s, EETLPPrefixBlk%c\n", flag(w, PCI_EXP_DEVCTL2_10BIT_TAG_REQ), self.cap_express_devctl2_obff(PCI_EXP_DEVCTL2_OBFF(w)), flag(w, PCI_EXP_DEVCTL2_EE_TLP_BLK));
}

    pub fn cap_express_link2_speed_cap(&mut self, mut vector: u32) -> &'static str
{
  

  if (vector & 0x40) != 0
  {
    return "RsvdP";
  }
  if (vector & 0x20) != 0
  {
    return "2.5-64GT/s";
  }
  if (vector & 0x10) != 0
  {
    return "2.5-32GT/s";
  }
  if (vector & 0x08) != 0
  {
    return "2.5-16GT/s";
  }
  if (vector & 0x04) != 0
  {
    return "2.5-8GT/s";
  }
  if (vector & 0x02) != 0
  {
    return "2.5-5GT/s";
  }
  if (vector & 0x01) != 0
  {
    return "2.5GT/s";
  }

  return "Unknown";
}

    pub fn cap_express_link2_speed(&mut self, mut typ: u32) -> &'static str
{
  match typ
    {
      0 | 1 => {
	return "2.5GT/s";
      } // FALLTHROUGH?
      2 => {
	return "5GT/s";
      } // FALLTHROUGH?
      3 => {
	return "8GT/s";
      } // FALLTHROUGH?
      4 => {
        return "16GT/s";
      } // FALLTHROUGH?
      5 => {
        return "32GT/s";
      } // FALLTHROUGH?
      6 => {
        return "64GT/s";
      } // FALLTHROUGH?
      _ => {
	return "Unknown";
      }
    }
}

    pub fn cap_express_link2_deemphasis(&mut self, mut typ: u32) -> &'static str
{
  match typ
    {
      0 => {
	return "-6dB";
      } // FALLTHROUGH?
      1 => {
	return "-3.5dB";
      } // FALLTHROUGH?
      _ => {
	return "Unknown";
      }
    }
}

    pub fn cap_express_link2_compliance_preset(&mut self, mut typ: u32) -> &'static str
{
  match typ
    {
      0 => {
	return "-6dB de-emphasis, 0dB preshoot";
      } // FALLTHROUGH?
      1 => {
	return "-3.5dB de-emphasis, 0dB preshoot";
      } // FALLTHROUGH?
      2 => {
	return "-4.4dB de-emphasis, 0dB preshoot";
      } // FALLTHROUGH?
      3 => {
	return "-2.5dB de-emphasis, 0dB preshoot";
      } // FALLTHROUGH?
      4 => {
	return "0dB de-emphasis, 0dB preshoot";
      } // FALLTHROUGH?
      5 => {
	return "0dB de-emphasis, 1.9dB preshoot";
      } // FALLTHROUGH?
      6 => {
	return "0dB de-emphasis, 2.5dB preshoot";
      } // FALLTHROUGH?
      7 => {
	return "-6.0dB de-emphasis, 3.5dB preshoot";
      } // FALLTHROUGH?
      8 => {
	return "-3.5dB de-emphasis, 3.5dB preshoot";
      } // FALLTHROUGH?
      9 => {
	return "0dB de-emphasis, 3.5dB preshoot";
      } // FALLTHROUGH?
      _ => {
	return "Unknown";
      }
    }
}

    pub fn cap_express_link2_transmargin(&mut self, mut typ: u32) -> &'static str
{
  match typ
    {
      0 => {
	return "Normal Operating Range";
      } // FALLTHROUGH?
      1 => {
	return "800-1200mV(full-swing)/400-700mV(half-swing)";
      } // FALLTHROUGH?
      2 | 3 | 4 | 5 => {
	return "200-400mV(full-swing)/100-200mV(half-swing)";
      } // FALLTHROUGH?
      _ => {
	return "Unknown";
      }
    }
}

    pub fn cap_express_link2_crosslink_res(&mut self, mut crosslink: u32) -> &'static str
{
  match crosslink
    {
      0 => {
        return "unsupported";
      } // FALLTHROUGH?
      1 => {
        return "Upstream Port";
      } // FALLTHROUGH?
      2 => {
        return "Downstream Port";
      } // FALLTHROUGH?
      _ => {
        return "incomplete";
      }
    }
}

    pub fn cap_express_link2_component(&mut self, mut presence: u32) -> &'static str
{
  match presence
    {
      0 => {
        return "Link Down - Not Determined";
      } // FALLTHROUGH?
      1 => {
        return "Link Down - Not Present";
      } // FALLTHROUGH?
      2 => {
        return "Link Down - Present";
      } // FALLTHROUGH?
      4 => {
        return "Link Up - Present";
      } // FALLTHROUGH?
      5 => {
        return "Link Up - Present and DRS Received";
      } // FALLTHROUGH?
      _ => {
        return "Reserved";
      }
    }
}

    pub fn cap_express_link2(&mut self, d: usize, mut wh: u32, mut typ: u32)
{
  let mut l: u32 = 0;
  let mut w: u32 = 0;

  if !((typ == PCI_EXP_TYPE_ENDPOINT || typ == PCI_EXP_TYPE_LEG_END) && (self.devs[d].dev != 0 || self.devs[d].func != 0))
  {
    
    l = self.l(d, wh + PCI_EXP_LNKCAP2);
    if (l) != 0
    {
      pf!("\t\tLnkCap2: Supported Link Speeds: %s, Crosslink%c Retimer%c 2Retimers%c DRS%c\n", self.cap_express_link2_speed_cap(PCI_EXP_LNKCAP2_SPEED(l)), flag(l, PCI_EXP_LNKCAP2_CROSSLINK), flag(l, PCI_EXP_LNKCAP2_RETIMER), flag(l, PCI_EXP_LNKCAP2_2RETIMERS), flag(l, PCI_EXP_LNKCAP2_DRS));
    }

    w = self.w(d, wh + PCI_EXP_LNKCTL2);
    pf!("\t\tLnkCtl2: Target Link Speed: %s, EnterCompliance%c SpeedDis%c", self.cap_express_link2_speed(PCI_EXP_LNKCTL2_SPEED(w)), flag(w, PCI_EXP_LNKCTL2_CMPLNC), flag(w, PCI_EXP_LNKCTL2_SPEED_DIS));
    if typ == PCI_EXP_TYPE_DOWNSTREAM
    {
      pf!(", Selectable De-emphasis: %s", self.cap_express_link2_deemphasis(PCI_EXP_LNKCTL2_DEEMPHASIS(w)));
    }
    pf!("\n\t\t\t Transmit Margin: %s, EnterModifiedCompliance%c ComplianceSOS%c\n\t\t\t Compliance Preset/De-emphasis: %s\n", self.cap_express_link2_transmargin(PCI_EXP_LNKCTL2_MARGIN(w)), flag(w, PCI_EXP_LNKCTL2_MOD_CMPLNC), flag(w, PCI_EXP_LNKCTL2_CMPLNC_SOS), self.cap_express_link2_compliance_preset(PCI_EXP_LNKCTL2_COM_DEEMPHASIS(w)));
  }

  w = self.w(d, wh + PCI_EXP_LNKSTA2);
  pf!("\t\tLnkSta2: Current De-emphasis Level: %s, EqualizationComplete%c EqualizationPhase1%c\n\t\t\t EqualizationPhase2%c EqualizationPhase3%c LinkEqualizationRequest%c\n\t\t\t Retimer%c 2Retimers%c CrosslinkRes: %s, FltMode%c", self.cap_express_link2_deemphasis(PCI_EXP_LINKSTA2_DEEMPHASIS(w)), flag(w, PCI_EXP_LINKSTA2_EQU_COMP), flag(w, PCI_EXP_LINKSTA2_EQU_PHASE1), flag(w, PCI_EXP_LINKSTA2_EQU_PHASE2), flag(w, PCI_EXP_LINKSTA2_EQU_PHASE3), flag(w, PCI_EXP_LINKSTA2_EQU_REQ), flag(w, PCI_EXP_LINKSTA2_RETIMER), flag(w, PCI_EXP_LINKSTA2_2RETIMERS), self.cap_express_link2_crosslink_res(PCI_EXP_LINKSTA2_CROSSLINK(w)), flag(w, PCI_EXP_LINKSTA2_FLIT_MODE));

  if self.exp_downstream_port(typ) && (l & PCI_EXP_LNKCAP2_DRS) != 0
  {
    pf!(", DRS%c\n\t\t\t DownstreamComp: %s\n", flag(w, PCI_EXP_LINKSTA2_DRS_RCVD), self.cap_express_link2_component(PCI_EXP_LINKSTA2_COMPONENT(w)));
  }
  else
  {
    pf!("\n");
  }
}

    pub fn cap_express_slot2(&mut self, d: usize, mut wh: u32)
{
  
}

    pub fn cap_express_link_rcd(&mut self, d: usize)
{
  let mut t: u32 = 0; let mut aspm: u32 = 0; let mut cap_speed: u32 = 0; let mut cap_width: u32 = 0; let mut sta_speed: u32 = 0; let mut sta_width: u32 = 0;
  let mut w: u32 = 0;
  // pdev = devs[d]

  if (self.devs[d].rcd_link_cap) == 0
  {
    return;
  }

  t = self.devs[d].rcd_link_cap;
  aspm = (t & PCI_EXP_LNKCAP_ASPM) >> 10;
  cap_speed = t & PCI_EXP_LNKCAP_SPEED;
  cap_width = (t & PCI_EXP_LNKCAP_WIDTH) >> 4;
  pf!("\t\tLnkCap:\tPort #%d, Speed %s, Width x%d, ASPM %s", t >> 24, self.link_speed(cap_speed), cap_width, self.aspm_support(aspm));
  if (aspm) != 0
    {
      pf!(", Exit Latency ");
      if (aspm & 1) != 0
      {
        pf!("L0s %s", self.latency_l0s((t & PCI_EXP_LNKCAP_L0S) >> 12));
      }
      if (aspm & 2) != 0
      {
        pf!("%sL1 %s", if (aspm & 1) != 0 { ", " } else { "" }, self.latency_l1((t & PCI_EXP_LNKCAP_L1) >> 15));
      }
    }
  pf!("\n");
  pf!("\t\t\tClockPM%c Surprise%c LLActRep%c BwNot%c ASPMOptComp%c\n", flag(t, PCI_EXP_LNKCAP_CLOCKPM), flag(t, PCI_EXP_LNKCAP_SURPRISE), flag(t, PCI_EXP_LNKCAP_DLLA), flag(t, PCI_EXP_LNKCAP_LBNC), flag(t, PCI_EXP_LNKCAP_AOC));

  w = self.devs[d].rcd_link_ctrl as u32;
  pf!("\t\tLnkCtl:\tASPM %s;", self.aspm_enabled(w & PCI_EXP_LNKCTL_ASPM));
  pf!(" Disabled%c CommClk%c\n\t\t\tExtSynch%c ClockPM%c AutWidDis%c BWInt%c AutBWInt%c\n", flag(w, PCI_EXP_LNKCTL_DISABLE), flag(w, PCI_EXP_LNKCTL_CLOCK), flag(w, PCI_EXP_LNKCTL_XSYNCH), flag(w, PCI_EXP_LNKCTL_CLOCKPM), flag(w, PCI_EXP_LNKCTL_HWAUTWD), flag(w, PCI_EXP_LNKCTL_BWMIE), flag(w, PCI_EXP_LNKCTL_AUTBWIE));

  w = self.devs[d].rcd_link_status as u32;
  sta_speed = w & PCI_EXP_LNKSTA_SPEED;
  sta_width = (w & PCI_EXP_LNKSTA_WIDTH) >> 4;
  pf!("\t\tLnkSta:\tSpeed %s%s, Width x%d%s\n", self.link_speed(sta_speed), self.link_compare(PCI_EXP_TYPE_ROOT_INT_EP, sta_speed, cap_speed), sta_width, self.link_compare(PCI_EXP_TYPE_ROOT_INT_EP, sta_width, cap_width));
  pf!("\t\t\tTrErr%c Train%c SlotClk%c DLActive%c BWMgmt%c ABWMgmt%c\n", flag(w, PCI_EXP_LNKSTA_TR_ERR), flag(w, PCI_EXP_LNKSTA_TRAIN), flag(w, PCI_EXP_LNKSTA_SL_CLK), flag(w, PCI_EXP_LNKSTA_DL_ACT), flag(w, PCI_EXP_LNKSTA_BWMGMT), flag(w, PCI_EXP_LNKSTA_AUTBW));
}

    pub fn cap_express(&mut self, d: usize, mut wh: u32, mut cap: u32) -> u32
{
  let mut typ: u32 = (cap & PCI_EXP_FLAGS_TYPE) >> 4;
  let mut size: u32 = 0;
  let mut slot: u32 = 0;
  let mut link: u32 = 1;

  pf!("Express ");
  if self.verbose >= 2
  {
    pf!("(v%d) ", cap & PCI_EXP_FLAGS_VERS);
  }
  match typ
    {
      PCI_EXP_TYPE_ENDPOINT => {
      pf!("Endpoint");
      }
      PCI_EXP_TYPE_LEG_END => {
      pf!("Legacy Endpoint");
      }
      PCI_EXP_TYPE_ROOT_PORT => {
      slot = cap & PCI_EXP_FLAGS_SLOT;
      pf!("Root Port (Slot%c)", flag(cap, PCI_EXP_FLAGS_SLOT));
      }
      PCI_EXP_TYPE_UPSTREAM => {
      pf!("Upstream Port");
      }
      PCI_EXP_TYPE_DOWNSTREAM => {
      slot = cap & PCI_EXP_FLAGS_SLOT;
      pf!("Downstream Port (Slot%c)", flag(cap, PCI_EXP_FLAGS_SLOT));
      }
      PCI_EXP_TYPE_PCI_BRIDGE => {
      pf!("PCI-Express to PCI/PCI-X Bridge");
      }
      PCI_EXP_TYPE_PCIE_BRIDGE => {
      slot = cap & PCI_EXP_FLAGS_SLOT;
      pf!("PCI/PCI-X to PCI-Express Bridge (Slot%c)", flag(cap, PCI_EXP_FLAGS_SLOT));
      }
      PCI_EXP_TYPE_ROOT_INT_EP => {
      link = 0;
      pf!("Root Complex Integrated Endpoint");
      }
      PCI_EXP_TYPE_ROOT_EC => {
      link = 0;
      pf!("Root Complex Event Collector");
      }
      _ => {
      pf!("Unknown type %d", typ);
      }
  }
  pf!(", IntMsgNum %d", (cap & PCI_EXP_FLAGS_IRQ) >> 9);
  if (cap & PCI_EXP_FLAGS_FLIT_MODE) != 0
  {
    pf!(", FLIT Mode Supported\n");
  }
  else
  {
    pf!("\n");
  }

  if self.verbose < 2
  {
    return typ;
  }

  size = 16;
  if (slot) != 0
  {
    size = 24;
  }
  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_ROOT_EC
  {
    size = 32;
  }
  if !self.config_fetch(d, wh + PCI_EXP_DEVCAP, size)
  {
    return typ;
  }

  self.cap_express_dev(d, wh, typ);
  if (link) != 0
  {
    self.cap_express_link(d, wh, typ);
  }
  else if (self.devs[d].rcd_link_cap) != 0
  {
    self.cap_express_link_rcd(d);
  }
   
  if (slot) != 0
  {
    self.cap_express_slot(d, wh);
  }
  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_ROOT_EC
  {
    self.cap_express_root(d, wh);
  }

  if (cap & PCI_EXP_FLAGS_VERS) < 2
  {
    return typ;
  }

  size = 16;
  if (slot) != 0
  {
    size = 24;
  }
  if !self.config_fetch(d, wh + PCI_EXP_DEVCAP2, size)
  {
    return typ;
  }

  self.cap_express_dev2(d, wh, typ);
  if (link) != 0
  {
    self.cap_express_link2(d, wh, typ);
  }
  if (slot) != 0
  {
    self.cap_express_slot2(d, wh);
  }
  return typ;
}

    pub fn cap_msix(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  let mut off: u32 = 0;

  pf!("MSI-X: Enable%c Count=%d Masked%c\n", flag(cap, PCI_MSIX_ENABLE), (cap & PCI_MSIX_TABSIZE) + 1, flag(cap, PCI_MSIX_MASK));
  if self.verbose < 2 || !self.config_fetch(d, wh + PCI_MSIX_TABLE, 8)
  {
    return;
  }

  off = self.l(d, wh + PCI_MSIX_TABLE);
  pf!("\t\tVector table: BAR=%d offset=%08x\n", off & PCI_MSIX_BIR, off & !PCI_MSIX_BIR);
  off = self.l(d, wh + PCI_MSIX_PBA);
  pf!("\t\tPBA: BAR=%d offset=%08x\n", off & PCI_MSIX_BIR, off & !PCI_MSIX_BIR);
}

    pub fn cap_slotid(&mut self, mut cap: u32)
{
  let mut esr: u32 = cap & 0xff;
  let mut chs: u32 = cap >> 8;

  pf!("Slot ID: %d slots, First%c, chassis %02x\n", esr & PCI_SID_ESR_NSLOTS, flag(esr, PCI_SID_ESR_FIC), chs);
}

    pub fn cap_ssvid(&mut self, d: usize, mut wh: u32)
{
  let mut subsys_v: u32 = 0; let mut subsys_d: u32 = 0;
  let mut ssnamebuf = String::new();

  if !self.config_fetch(d, wh, 8)
  {
    return;
  }
  subsys_v = self.w(d, wh + PCI_SSVID_VENDOR);
  subsys_d = self.w(d, wh + PCI_SSVID_DEVICE);
  pf!("Subsystem: %s\n", &self.lookup_name(256, crate::names::PCI_LOOKUP_SUBSYSTEM | crate::names::PCI_LOOKUP_VENDOR | crate::names::PCI_LOOKUP_DEVICE, crate::names::Q::SubVendorDevice(self.devs[d].vendor_id as u32, self.devs[d].device_id as u32, subsys_v, subsys_d)).unwrap());
}

    pub fn cap_debug_port(&mut self, mut cap: u32)
{
  let mut bar: u32 = cap >> 13;
  let mut pos: u32 = cap & 0x1fff;
  pf!("Debug port: BAR=%d offset=%04x\n", bar, pos);
}

    pub fn cap_af(&mut self, d: usize, mut wh: u32)
{
  let mut reg: u32 = 0;

  pf!("PCI Advanced Features\n");
  if self.verbose < 2 || !self.config_fetch(d, wh + PCI_AF_CAP, 3)
  {
    return;
  }

  reg = self.b(d, wh + PCI_AF_CAP);
  pf!("\t\tAFCap: TP%c FLR%c\n", flag(reg, PCI_AF_CAP_TP), flag(reg, PCI_AF_CAP_FLR));
  reg = self.b(d, wh + PCI_AF_CTRL);
  pf!("\t\tAFCtrl: FLR%c\n", flag(reg, PCI_AF_CTRL_FLR));
  reg = self.b(d, wh + PCI_AF_STATUS);
  pf!("\t\tAFStatus: TP%c\n", flag(reg, PCI_AF_STATUS_TP));
}

    pub fn cap_sata_hba(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  let mut bars: u32 = 0;
  let mut bar: u32 = 0;

  pf!("SATA HBA v%d.%d", BITS(cap, 4, 4), BITS(cap, 0, 4));
  if self.verbose < 2 || !self.config_fetch(d, wh + PCI_SATA_HBA_BARS, 4)
    {
      pf!("\n");
      return;
    }

  bars = self.l(d, wh + PCI_SATA_HBA_BARS);
  bar = BITS(bars, 0, 4);
  if bar >= 4 && bar <= 9
  {
    pf!(" BAR%d Offset=%08x\n", bar - 4, BITS(bars, 4, 20));
  }
  else if bar == 15
  {
    pf!(" InCfgSpace\n");
  }
  else
  {
    pf!(" BAR??%d\n", bar);
  }
}

    pub fn cap_ea_property(&mut self, mut p: u32, mut is_secondary: u32) -> Option<&'static str>
{
  match p
  {
      0x00 => {
    return Some("memory space, non-prefetchable");
      } // FALLTHROUGH?
      0x01 => {
    return Some("memory space, prefetchable");
      } // FALLTHROUGH?
      0x02 => {
    return Some("I/O space");
      } // FALLTHROUGH?
      0x03 => {
    return Some("VF memory space, prefetchable");
      } // FALLTHROUGH?
      0x04 => {
    return Some("VF memory space, non-prefetchable");
      } // FALLTHROUGH?
      0x05 => {
    return Some("allocation behind bridge, non-prefetchable memory");
      } // FALLTHROUGH?
      0x06 => {
    return Some("allocation behind bridge, prefetchable memory");
      } // FALLTHROUGH?
      0x07 => {
    return Some("allocation behind bridge, I/O space");
      } // FALLTHROUGH?
      0xfd => {
    return Some("memory space resource unavailable for use");
      } // FALLTHROUGH?
      0xfe => {
    return Some("I/O space resource unavailable for use");
      } // FALLTHROUGH?
      0xff => {
    if is_secondary != 0
    {
      return Some("entry unavailable for use, PrimaryProperties should be used");
    }
    else
    {
      return Some("entry unavailable for use");
    }
      } // FALLTHROUGH?
      _ => {
    return None;
      }
  }
}

    pub fn cap_ea(&mut self, d: usize, mut wh: u32, mut cap: u32)
{
  let mut entry: u32 = 0;
  let mut entry_base: u32 = wh + 4;
  let mut num_entries: u32 = BITS(cap, 0, 6);
  let mut htype: u32 = (self.b(d, PCI_HEADER_TYPE) & 0x7f) as u8 as u32;
  pf!("Enhanced Allocation (EA): NumEntries=%u", num_entries);
  if htype == PCI_HEADER_TYPE_BRIDGE
  {
    let mut fixed_sub: u32 = 0; let mut fixed_sec: u32 = 0;

    entry_base += 4;
    if !self.config_fetch(d, wh + 4, 2)
    {
      pf!("\n");
      return;
    }
    fixed_sec = self.b(d, wh + PCI_EA_CAP_TYPE1_SECONDARY);
    fixed_sub = self.b(d, wh + PCI_EA_CAP_TYPE1_SUBORDINATE);
    pf!(", secondary=%d, subordinate=%d", fixed_sec, fixed_sub);
  }
  pf!("\n");
  if self.verbose < 2
  {
    return;
  }

  for entry in 0..num_entries
  {
    let mut max_offset_high_pos: u32 = 0; let mut has_base_high: u32 = 0; let mut has_max_offset_high: u32 = 0;
    let mut entry_header: u32 = 0;
    let mut base: u32 = 0; let mut max_offset: u32 = 0;
    let mut es: u32 = 0; let mut bei: u32 = 0; let mut pp: u32 = 0; let mut sp: u32 = 0;
    let mut prop_text: Option<&str> = None;

    if !self.config_fetch(d, entry_base, 4)
    {
      return;
    }
    entry_header = self.l(d, entry_base);
    es = BITS(entry_header, 0, 3);
    bei = BITS(entry_header, 4, 4);
    pp = BITS(entry_header, 8, 8);
    sp = BITS(entry_header, 16, 8);
    if !self.config_fetch(d, entry_base + 4, es * 4)
    {
      return;
    }
    pf!("\t\tEntry %u: Enable%c Writable%c EntrySize=%u\n", entry, flag(entry_header, PCI_EA_CAP_ENT_ENABLE), flag(entry_header, PCI_EA_CAP_ENT_WRITABLE), es);
    pf!("\t\t\t BAR Equivalent Indicator: ");
    match bei
    {
        0 | 1 | 2 | 3 | 4 | 5 => {
      pf!("BAR %u", bei);
        }
        6 => {
      pf!("resource behind function");
        }
        7 => {
      pf!("not indicated");
        }
        8 => {
      pf!("expansion ROM");
        }
        9 | 10 | 11 | 12 | 13 | 14 => {
      pf!("VF-BAR %u", bei - 9);
        }
        _ => {
      pf!("reserved");
        }
    }
    pf!("\n");

    prop_text = self.cap_ea_property(pp, 0);
    pf!("\t\t\t PrimaryProperties: ");
    if let Some(prop_text) = prop_text
    {
      pf!("%s\n", prop_text);
    }
    else
    {
      pf!("[%02x]\n", pp);
    }

    prop_text = self.cap_ea_property(sp, 1);
    pf!("\t\t\t SecondaryProperties: ");
    if let Some(prop_text) = prop_text
    {
      pf!("%s\n", prop_text);
    }
    else
    {
      pf!("[%02x]\n", sp);
    }

    base = self.l(d, entry_base + 4);
    has_base_high = ((base & 2) != 0) as u32;
    base &= !3;

    max_offset = self.l(d, entry_base + 8);
    has_max_offset_high = ((max_offset & 2) != 0) as u32;
    max_offset |= 3;
    max_offset_high_pos = entry_base + 12;

    pf!("\t\t\t Base: ");
    if (has_base_high) != 0
    {
      let mut base_high: u32 = self.l(d, entry_base + 12);
      pf!("%x", base_high);
      max_offset_high_pos += 4;
    }
    pf!("%08x\n", base);

    pf!("\t\t\t MaxOffset: ");
    if (has_max_offset_high) != 0
    {
      let mut max_offset_high: u32 = self.l(d, max_offset_high_pos);
      pf!("%x", max_offset_high);
    }
    pf!("%08x\n", max_offset);

    entry_base += 4 + 4 * es;
  }
}

    pub fn show_caps(&mut self, d: usize, mut wh: u32)
{
  let mut can_have_ext_caps: u32 = 0;
  let mut typ: u32 = !0;

  if (self.w(d, PCI_STATUS) & PCI_STATUS_CAP_LIST) != 0
    {
      let mut been_there = [0u8; 256];
      wh = self.b(d, wh) & !3;
      while (wh) != 0
	{
	  let mut id: u32 = 0; let mut next: u32 = 0; let mut cap: u32 = 0;
	  pf!("\tCapabilities: ");
	  if !self.config_fetch(d, wh, 4)
	    {
	      crate::fmt::puts("<access denied>");
	      break;
	    }
	  id = self.b(d, wh + PCI_CAP_LIST_ID);
	  next = self.b(d, wh + PCI_CAP_LIST_NEXT) & !3;
	  cap = self.w(d, wh + PCI_CAP_FLAGS);
	  pf!("[%02x] ", wh);
	  been_there[wh as usize] = been_there[wh as usize].wrapping_add(1);
	  if been_there[wh as usize] != 1
	    {
	      pf!("<chain looped>\n");
	      break;
	    }
	  if id == 0xff
	    {
	      pf!("<chain broken>\n");
	      break;
	    }
	  match id
	    {
	      PCI_CAP_ID_NULL => {
	      pf!("Null\n");
	      }
	      PCI_CAP_ID_PM => {
	      self.cap_pm(d, wh, cap);
	      }
	      PCI_CAP_ID_AGP => {
	      self.cap_agp(d, wh, cap);
	      }
	      PCI_CAP_ID_VPD => {
	      self.cap_vpd(d);
	      }
	      PCI_CAP_ID_SLOTID => {
	      self.cap_slotid(cap);
	      }
	      PCI_CAP_ID_MSI => {
	      self.cap_msi(d, wh, cap);
	      }
	      PCI_CAP_ID_CHSWP => {
	      pf!("CompactPCI hot-swap <?>\n");
	      }
	      PCI_CAP_ID_PCIX => {
	      self.cap_pcix(d, wh);
	      can_have_ext_caps = 1;
	      }
	      PCI_CAP_ID_HT => {
	      self.cap_ht(d, wh, cap);
	      }
	      PCI_CAP_ID_VNDR => {
	      self.show_vendor_caps(d, wh, cap);
	      }
	      PCI_CAP_ID_DBG => {
	      self.cap_debug_port(cap);
	      }
	      PCI_CAP_ID_CCRC => {
	      pf!("CompactPCI central resource control <?>\n");
	      }
	      PCI_CAP_ID_HOTPLUG => {
	      pf!("Hot-plug capable\n");
	      }
	      PCI_CAP_ID_SSVID => {
	      self.cap_ssvid(d, wh);
	      }
	      PCI_CAP_ID_AGP3 => {
	      pf!("AGP3 <?>\n");
	      }
	      PCI_CAP_ID_SECURE => {
	      pf!("Secure device <?>\n");
	      }
	      PCI_CAP_ID_EXP => {
	      typ = self.cap_express(d, wh, cap);
	      can_have_ext_caps = 1;
	      }
	      PCI_CAP_ID_MSIX => {
	      self.cap_msix(d, wh, cap);
	      }
	      PCI_CAP_ID_SATA => {
	      self.cap_sata_hba(d, wh, cap);
	      }
	      PCI_CAP_ID_AF => {
	      self.cap_af(d, wh);
	      }
	      PCI_CAP_ID_EA => {
	      self.cap_ea(d, wh, cap);
	      }
	      _ => {
	      pf!("Capability ID %#02x [%04x]\n", id, cap);
	      }
	    }
	  wh = next;
	}
    }
  if (can_have_ext_caps) != 0
  {
    self.show_ext_caps(d, typ);
  }
}

}

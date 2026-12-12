//! Porte de pciutils 3.14.0 ls-ecaps.c (traduzido e revisado à mão).
#![allow(unused_mut, unused_variables, unused_assignments, unused_parens, unused_imports)]
use crate::fmt::{flag, putchar, BIT, BITS, TABLE};
use crate::header::*;
use crate::pci::*;

impl L {

// #include <stdio.h>
// #include <string.h>

// #include "lspci.h"

    pub fn cap_tph(&mut self, d: usize, mut wh: u32)
{
  let mut tph_cap: u32 = 0;
  pf!("Transaction Processing Hints\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_TPH_CAPABILITIES, 4)
  {
    return;
  }

  tph_cap = self.l(d, wh + PCI_TPH_CAPABILITIES);

  if (tph_cap & PCI_TPH_INTVEC_SUP) != 0
  {
    pf!("\t\tInterrupt vector mode supported\n");
  }
  if (tph_cap & PCI_TPH_DEV_SUP) != 0
  {
    pf!("\t\tDevice specific mode supported\n");
  }
  if (tph_cap & PCI_TPH_EXT_REQ_SUP) != 0
  {
    pf!("\t\tExtended requester support\n");
  }

  match tph_cap & PCI_TPH_ST_LOC_MASK
  {
      PCI_TPH_ST_NONE => {
    pf!("\t\tNo steering table available\n");
      }
      PCI_TPH_ST_CAP => {
    pf!("\t\tSteering table in TPH capability structure\n");
      }
      PCI_TPH_ST_MSIX => {
    pf!("\t\tSteering table in MSI-X table\n");
      }
      _ => {
    pf!("\t\tReserved steering table location\n");
      }
  }
}

    pub fn cap_ltr_scale(&mut self, mut scale: u32) -> u32
{
  return 1 << (scale * 5);
}

    pub fn cap_ltr(&mut self, d: usize, mut wh: u32)
{
  let mut scale: u32 = 0;
  let mut snoop: u32 = 0; let mut nosnoop: u32 = 0;
  pf!("Latency Tolerance Reporting\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_LTR_MAX_SNOOP, 4)
  {
    return;
  }

  snoop = self.w(d, wh + PCI_LTR_MAX_SNOOP);
  scale = self.cap_ltr_scale((snoop >> PCI_LTR_SCALE_SHIFT) & PCI_LTR_SCALE_MASK);
  pf!("\t\tMax snoop latency: %lluns\n", ((snoop as u64) & PCI_LTR_VALUE_MASK as u64) * scale as u64);

  nosnoop = self.w(d, wh + PCI_LTR_MAX_NOSNOOP);
  scale = self.cap_ltr_scale((nosnoop >> PCI_LTR_SCALE_SHIFT) & PCI_LTR_SCALE_MASK);
  pf!("\t\tMax no snoop latency: %lluns\n", ((nosnoop as u64) & PCI_LTR_VALUE_MASK as u64) * scale as u64);
}

    pub fn cap_sec(&mut self, d: usize, mut wh: u32)
{
  let mut ctrl3: u32 = 0; let mut lane_err_stat: u32 = 0;
  let mut lane: u32 = 0;
  pf!("Secondary PCI Express\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_SEC_LNKCTL3, 12)
  {
    return;
  }

  ctrl3 = self.w(d, wh + PCI_SEC_LNKCTL3);
  pf!("\t\tLnkCtl3: LnkEquIntrruptEn%c PerformEqu%c\n", flag(ctrl3, PCI_SEC_LNKCTL3_LNK_EQU_REQ_INTR_EN), flag(ctrl3, PCI_SEC_LNKCTL3_PERFORM_LINK_EQU));

  lane_err_stat = self.w(d, wh + PCI_SEC_LANE_ERR);
  pf!("\t\tLaneErrStat: ");
  if (lane_err_stat) != 0
    {
      pf!("LaneErr at lane:");
      lane = 0;
      while lane_err_stat != 0
        {
          if BITS(lane_err_stat, 0, 1) != 0
          {
            pf!(" %u", lane);
          }
          lane_err_stat >>= 1;
          lane += 1;
        }
    }
  else
  {
    pf!("0");
  }
  pf!("\n");
}

    pub fn cap_dsn(&mut self, d: usize, mut wh: u32)
{
  let mut t1: u32 = 0; let mut t2: u32 = 0;
  if !self.config_fetch(d, wh + 4, 8)
  {
    return;
  }
  t1 = self.l(d, wh + 4);
  t2 = self.l(d, wh + 8);
  pf!("Device Serial Number %02x-%02x-%02x-%02x-%02x-%02x-%02x-%02x\n", t2 >> 24, (t2 >> 16) & 0xff, (t2 >> 8) & 0xff, t2 & 0xff, t1 >> 24, (t1 >> 16) & 0xff, (t1 >> 8) & 0xff, t1 & 0xff);
}

    pub fn cap_aer(&mut self, d: usize, mut wh: u32, mut typ: u32)
{
  let mut l: u32 = 0; let mut l0: u32 = 0; let mut l1: u32 = 0; let mut l2: u32 = 0; let mut l3: u32 = 0;
  let mut w: u32 = 0;

  pf!("Advanced Error Reporting\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_ERR_UNCOR_STATUS, 40)
  {
    return;
  }

  l = self.l(d, wh + PCI_ERR_UNCOR_STATUS);
  pf!("\t\tUESta:\tDLP%c SDES%c TLP%c FCP%c CmpltTO%c CmpltAbrt%c UnxCmplt%c RxOF%c MalfTLP%c\n\t\t\tECRC%c UnsupReq%c ACSViol%c UncorrIntErr%c BlockedTLP%c AtomicOpBlocked%c TLPBlockedErr%c\n\t\t\tPoisonTLPBlocked%c DMWrReqBlocked%c IDECheck%c MisIDETLP%c PCRC_CHECK%c TLPXlatBlocked%c\n", flag(l, PCI_ERR_UNC_DLP), flag(l, PCI_ERR_UNC_SDES), flag(l, PCI_ERR_UNC_POISON_TLP), flag(l, PCI_ERR_UNC_FCP), flag(l, PCI_ERR_UNC_COMP_TIME), flag(l, PCI_ERR_UNC_COMP_ABORT), flag(l, PCI_ERR_UNC_UNX_COMP), flag(l, PCI_ERR_UNC_RX_OVER), flag(l, PCI_ERR_UNC_MALF_TLP), flag(l, PCI_ERR_UNC_ECRC), flag(l, PCI_ERR_UNC_UNSUP), flag(l, PCI_ERR_UNC_ACS_VIOL), flag(l, PCI_ERR_UNC_INTERNAL), flag(l, PCI_ERR_UNC_MC_BLOCKED_TLP), flag(l, PCI_ERR_UNC_ATOMICOP_EGRESS_BLOCKED), flag(l, PCI_ERR_UNC_TLP_PREFIX_BLOCKED), flag(l, PCI_ERR_UNC_POISONED_TLP_EGRESS), flag(l, PCI_ERR_UNC_DMWR_REQ_EGRESS_BLOCKED), flag(l, PCI_ERR_UNC_IDE_CHECK), flag(l, PCI_ERR_UNC_MISR_IDE_TLP), flag(l, PCI_ERR_UNC_PCRC_CHECK), flag(l, PCI_ERR_UNC_TLP_XLAT_EGRESS_BLOCKED));
  l = self.l(d, wh + PCI_ERR_UNCOR_MASK);
  pf!("\t\tUEMsk:\tDLP%c SDES%c TLP%c FCP%c CmpltTO%c CmpltAbrt%c UnxCmplt%c RxOF%c MalfTLP%c\n\t\t\tECRC%c UnsupReq%c ACSViol%c UncorrIntErr%c BlockedTLP%c AtomicOpBlocked%c TLPBlockedErr%c\n\t\t\tPoisonTLPBlocked%c DMWrReqBlocked%c IDECheck%c MisIDETLP%c PCRC_CHECK%c TLPXlatBlocked%c\n", flag(l, PCI_ERR_UNC_DLP), flag(l, PCI_ERR_UNC_SDES), flag(l, PCI_ERR_UNC_POISON_TLP), flag(l, PCI_ERR_UNC_FCP), flag(l, PCI_ERR_UNC_COMP_TIME), flag(l, PCI_ERR_UNC_COMP_ABORT), flag(l, PCI_ERR_UNC_UNX_COMP), flag(l, PCI_ERR_UNC_RX_OVER), flag(l, PCI_ERR_UNC_MALF_TLP), flag(l, PCI_ERR_UNC_ECRC), flag(l, PCI_ERR_UNC_UNSUP), flag(l, PCI_ERR_UNC_ACS_VIOL), flag(l, PCI_ERR_UNC_INTERNAL), flag(l, PCI_ERR_UNC_MC_BLOCKED_TLP), flag(l, PCI_ERR_UNC_ATOMICOP_EGRESS_BLOCKED), flag(l, PCI_ERR_UNC_TLP_PREFIX_BLOCKED), flag(l, PCI_ERR_UNC_POISONED_TLP_EGRESS), flag(l, PCI_ERR_UNC_DMWR_REQ_EGRESS_BLOCKED), flag(l, PCI_ERR_UNC_IDE_CHECK), flag(l, PCI_ERR_UNC_MISR_IDE_TLP), flag(l, PCI_ERR_UNC_PCRC_CHECK), flag(l, PCI_ERR_UNC_TLP_XLAT_EGRESS_BLOCKED));
  l = self.l(d, wh + PCI_ERR_UNCOR_SEVER);
  pf!("\t\tUESvrt:\tDLP%c SDES%c TLP%c FCP%c CmpltTO%c CmpltAbrt%c UnxCmplt%c RxOF%c MalfTLP%c\n\t\t\tECRC%c UnsupReq%c ACSViol%c UncorrIntErr%c BlockedTLP%c AtomicOpBlocked%c TLPBlockedErr%c\n\t\t\tPoisonTLPBlocked%c DMWrReqBlocked%c IDECheck%c MisIDETLP%c PCRC_CHECK%c TLPXlatBlocked%c\n", flag(l, PCI_ERR_UNC_DLP), flag(l, PCI_ERR_UNC_SDES), flag(l, PCI_ERR_UNC_POISON_TLP), flag(l, PCI_ERR_UNC_FCP), flag(l, PCI_ERR_UNC_COMP_TIME), flag(l, PCI_ERR_UNC_COMP_ABORT), flag(l, PCI_ERR_UNC_UNX_COMP), flag(l, PCI_ERR_UNC_RX_OVER), flag(l, PCI_ERR_UNC_MALF_TLP), flag(l, PCI_ERR_UNC_ECRC), flag(l, PCI_ERR_UNC_UNSUP), flag(l, PCI_ERR_UNC_ACS_VIOL), flag(l, PCI_ERR_UNC_INTERNAL), flag(l, PCI_ERR_UNC_MC_BLOCKED_TLP), flag(l, PCI_ERR_UNC_ATOMICOP_EGRESS_BLOCKED), flag(l, PCI_ERR_UNC_TLP_PREFIX_BLOCKED), flag(l, PCI_ERR_UNC_POISONED_TLP_EGRESS), flag(l, PCI_ERR_UNC_DMWR_REQ_EGRESS_BLOCKED), flag(l, PCI_ERR_UNC_IDE_CHECK), flag(l, PCI_ERR_UNC_MISR_IDE_TLP), flag(l, PCI_ERR_UNC_PCRC_CHECK), flag(l, PCI_ERR_UNC_TLP_XLAT_EGRESS_BLOCKED));
  l = self.l(d, wh + PCI_ERR_COR_STATUS);
  pf!("\t\tCESta:\tRxErr%c BadTLP%c BadDLLP%c Rollover%c Timeout%c AdvNonFatalErr%c CorrIntErr%c HeaderOF%c\n", flag(l, PCI_ERR_COR_RCVR), flag(l, PCI_ERR_COR_BAD_TLP), flag(l, PCI_ERR_COR_BAD_DLLP), flag(l, PCI_ERR_COR_REP_ROLL), flag(l, PCI_ERR_COR_REP_TIMER), flag(l, PCI_ERR_COR_REP_ANFE), flag(l, PCI_ERR_COR_INTERNAL), flag(l, PCI_ERR_COR_HDRLOG_OVER));
  l = self.l(d, wh + PCI_ERR_COR_MASK);
  pf!("\t\tCEMsk:\tRxErr%c BadTLP%c BadDLLP%c Rollover%c Timeout%c AdvNonFatalErr%c CorrIntErr%c HeaderOF%c\n", flag(l, PCI_ERR_COR_RCVR), flag(l, PCI_ERR_COR_BAD_TLP), flag(l, PCI_ERR_COR_BAD_DLLP), flag(l, PCI_ERR_COR_REP_ROLL), flag(l, PCI_ERR_COR_REP_TIMER), flag(l, PCI_ERR_COR_REP_ANFE), flag(l, PCI_ERR_COR_INTERNAL), flag(l, PCI_ERR_COR_HDRLOG_OVER));
  l = self.l(d, wh + PCI_ERR_CAP);
  pf!("\t\tAERCap:\tFirst Error Pointer: %02x, ECRCGenCap%c ECRCGenEn%c ECRCChkCap%c ECRCChkEn%c\n\t\t\tMultHdrRecCap%c MultHdrRecEn%c TLPPfxPres%c HdrLogCap%c\n", PCI_ERR_CAP_FEP(l), flag(l, PCI_ERR_CAP_ECRC_GENC), flag(l, PCI_ERR_CAP_ECRC_GENE), flag(l, PCI_ERR_CAP_ECRC_CHKC), flag(l, PCI_ERR_CAP_ECRC_CHKE), flag(l, PCI_ERR_CAP_MULT_HDRC), flag(l, PCI_ERR_CAP_MULT_HDRE), flag(l, PCI_ERR_CAP_TLP_PFX), flag(l, PCI_ERR_CAP_HDR_LOG));

  l0 = self.l(d, wh + PCI_ERR_HEADER_LOG);
  l1 = self.l(d, wh + PCI_ERR_HEADER_LOG + 4);
  l2 = self.l(d, wh + PCI_ERR_HEADER_LOG + 8);
  l3 = self.l(d, wh + PCI_ERR_HEADER_LOG + 12);
  pf!("\t\tHeaderLog: %08x %08x %08x %08x\n", l0, l1, l2, l3);

  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_ROOT_EC
    {
      if !self.config_fetch(d, wh + PCI_ERR_ROOT_COMMAND, 12)
      {
        return;
      }

      l = self.l(d, wh + PCI_ERR_ROOT_COMMAND);
      pf!("\t\tRootCmd: CERptEn%c NFERptEn%c FERptEn%c\n", flag(l, PCI_ERR_ROOT_CMD_COR_EN), flag(l, PCI_ERR_ROOT_CMD_NONFATAL_EN), flag(l, PCI_ERR_ROOT_CMD_FATAL_EN));

      l = self.l(d, wh + PCI_ERR_ROOT_STATUS);
      pf!("\t\tRootSta: CERcvd%c MultCERcvd%c UERcvd%c MultUERcvd%c\n\t\t\t FirstFatal%c NonFatalMsg%c FatalMsg%c IntMsgNum %d\n", flag(l, PCI_ERR_ROOT_COR_RCV), flag(l, PCI_ERR_ROOT_MULTI_COR_RCV), flag(l, PCI_ERR_ROOT_UNCOR_RCV), flag(l, PCI_ERR_ROOT_MULTI_UNCOR_RCV), flag(l, PCI_ERR_ROOT_FIRST_FATAL), flag(l, PCI_ERR_ROOT_NONFATAL_RCV), flag(l, PCI_ERR_ROOT_FATAL_RCV), PCI_ERR_MSG_NUM(l));

      w = self.w(d, wh + PCI_ERR_ROOT_COR_SRC);
      pf!("\t\tErrorSrc: ERR_COR: %04x ", w);

      w = self.w(d, wh + PCI_ERR_ROOT_SRC);
      pf!("ERR_FATAL/NONFATAL: %04x\n", w);
    }
}

    pub fn cap_dpc(&mut self, d: usize, mut wh: u32)
{
  let mut l: u32 = 0;

  pf!("Downstream Port Containment\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_DPC_CAP, 8)
  {
    return;
  }

  l = self.w(d, wh + PCI_DPC_CAP);
  pf!("\t\tDpcCap:\tIntMsgNum %d, RPExt%c PoisonedTLP%c SwTrigger%c RP PIO Log %d, DL_ActiveErr%c\n", PCI_DPC_CAP_INT_MSG(l), flag(l, PCI_DPC_CAP_RP_EXT), flag(l, PCI_DPC_CAP_TLP_BLOCK), flag(l, PCI_DPC_CAP_SW_TRIGGER), PCI_DPC_CAP_RP_LOG(l), flag(l, PCI_DPC_CAP_DL_ACT_ERR));

  l = self.w(d, wh + PCI_DPC_CTL);
  pf!("\t\tDpcCtl:\tTrigger:%x Cmpl%c INT%c ErrCor%c PoisonedTLP%c SwTrigger%c DL_ActiveErr%c\n", PCI_DPC_CTL_TRIGGER(l), flag(l, PCI_DPC_CTL_CMPL), flag(l, PCI_DPC_CTL_INT), flag(l, PCI_DPC_CTL_ERR_COR), flag(l, PCI_DPC_CTL_TLP), flag(l, PCI_DPC_CTL_SW_TRIGGER), flag(l, PCI_DPC_CTL_DL_ACTIVE));

  l = self.w(d, wh + PCI_DPC_STATUS);
  pf!("\t\tDpcSta:\tTrigger%c Reason:%02x INT%c RPBusy%c TriggerExt:%02x RP PIO ErrPtr:%02x\n", flag(l, PCI_DPC_STS_TRIGGER), PCI_DPC_STS_REASON(l), flag(l, PCI_DPC_STS_INT), flag(l, PCI_DPC_STS_RP_BUSY), PCI_DPC_STS_TRIGGER_EXT(l), PCI_DPC_STS_PIO_FEP(l));

  l = self.w(d, wh + PCI_DPC_SOURCE);
  pf!("\t\tSource:\t%04x\n", l);
}

    pub fn cap_acs(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;

  pf!("Access Control Services\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_ACS_CAP, 4)
  {
    return;
  }

  w = self.w(d, wh + PCI_ACS_CAP);
  pf!("\t\tACSCap:\tSrcValid%c TransBlk%c ReqRedir%c CmpltRedir%c UpstreamFwd%c EgressCtrl%c DirectTrans%c\n", flag(w, PCI_ACS_CAP_VALID), flag(w, PCI_ACS_CAP_BLOCK), flag(w, PCI_ACS_CAP_REQ_RED), flag(w, PCI_ACS_CAP_CMPLT_RED), flag(w, PCI_ACS_CAP_FORWARD), flag(w, PCI_ACS_CAP_EGRESS), flag(w, PCI_ACS_CAP_TRANS));
  w = self.w(d, wh + PCI_ACS_CTRL);
  pf!("\t\tACSCtl:\tSrcValid%c TransBlk%c ReqRedir%c CmpltRedir%c UpstreamFwd%c EgressCtrl%c DirectTrans%c\n", flag(w, PCI_ACS_CTRL_VALID), flag(w, PCI_ACS_CTRL_BLOCK), flag(w, PCI_ACS_CTRL_REQ_RED), flag(w, PCI_ACS_CTRL_CMPLT_RED), flag(w, PCI_ACS_CTRL_FORWARD), flag(w, PCI_ACS_CTRL_EGRESS), flag(w, PCI_ACS_CTRL_TRANS));
}

    pub fn cap_ari(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;

  pf!("Alternative Routing-ID Interpretation (ARI)\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_ARI_CAP, 4)
  {
    return;
  }

  w = self.w(d, wh + PCI_ARI_CAP);
  pf!("\t\tARICap:\tMFVC%c ACS%c, Next Function: %d\n", flag(w, PCI_ARI_CAP_MFVC), flag(w, PCI_ARI_CAP_ACS), PCI_ARI_CAP_NFN(w));
  w = self.w(d, wh + PCI_ARI_CTRL);
  pf!("\t\tARICtl:\tMFVC%c ACS%c, Function Group: %d\n", flag(w, PCI_ARI_CTRL_MFVC), flag(w, PCI_ARI_CTRL_ACS), PCI_ARI_CTRL_FG(w));
}

    pub fn cap_ats(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;

  pf!("Address Translation Service (ATS)\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_ATS_CAP, 4)
  {
    return;
  }

  w = self.w(d, wh + PCI_ATS_CAP);
  pf!("\t\tATSCap:\tInvalidate Queue Depth: %02x\n", PCI_ATS_CAP_IQD(w));
  w = self.w(d, wh + PCI_ATS_CTRL);
  pf!("\t\tATSCtl:\tEnable%c, Smallest Translation Unit: %02x\n", flag(w, PCI_ATS_CTRL_ENABLE), PCI_ATS_CTRL_STU(w));
}

    pub fn cap_pri(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;
  let mut l: u32 = 0;

  pf!("Page Request Interface (PRI)\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_PRI_CTRL, 0xc)
  {
    return;
  }

  w = self.w(d, wh + PCI_PRI_CTRL);
  pf!("\t\tPRICtl: Enable%c Reset%c\n", flag(w, PCI_PRI_CTRL_ENABLE), flag(w, PCI_PRI_CTRL_RESET));
  w = self.w(d, wh + PCI_PRI_STATUS);
  pf!("\t\tPRISta: RF%c UPRGI%c Stopped%c PASID%c\n", flag(w, PCI_PRI_STATUS_RF), flag(w, PCI_PRI_STATUS_UPRGI), flag(w, PCI_PRI_STATUS_STOPPED), flag(w, PCI_PRI_STATUS_PASID));
  l = self.l(d, wh + PCI_PRI_MAX_REQ);
  pf!("\t\tPage Request Capacity: %08x, ", l);
  l = self.l(d, wh + PCI_PRI_ALLOC_REQ);
  pf!("Page Request Allocation: %08x\n", l);
}

    pub fn cap_pasid(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;

  pf!("Process Address Space ID (PASID)\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_PASID_CAP, 4)
  {
    return;
  }

  w = self.w(d, wh + PCI_PASID_CAP);
  pf!("\t\tPASIDCap: Exec%c Priv%c, Max PASID Width: %02x\n", flag(w, PCI_PASID_CAP_EXEC), flag(w, PCI_PASID_CAP_PRIV), PCI_PASID_CAP_WIDTH(w));
  w = self.w(d, wh + PCI_PASID_CTRL);
  pf!("\t\tPASIDCtl: Enable%c Exec%c Priv%c\n", flag(w, PCI_PASID_CTRL_ENABLE), flag(w, PCI_PASID_CTRL_EXEC), flag(w, PCI_PASID_CTRL_PRIV));
}

    pub fn cap_sriov(&mut self, d: usize, mut wh: u32)
{
  let mut b: u32 = 0;
  let mut w: u32 = 0;
  let mut l: u32 = 0;
  let mut i: u32 = 0;

  pf!("Single Root I/O Virtualization (SR-IOV)\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_IOV_CAP, 0x3c)
  {
    return;
  }

  l = self.l(d, wh + PCI_IOV_CAP);
  pf!("\t\tIOVCap:\tMigration%c 10BitTagReq%c IntMsgNum %d\n", flag(l, PCI_IOV_CAP_VFM), flag(l, PCI_IOV_CAP_VF_10BIT_TAG_REQ), PCI_IOV_CAP_IMN(l));
  w = self.w(d, wh + PCI_IOV_CTRL);
  pf!("\t\tIOVCtl:\tEnable%c Migration%c Interrupt%c MSE%c ARIHierarchy%c 10BitTagReq%c\n", flag(w, PCI_IOV_CTRL_VFE), flag(w, PCI_IOV_CTRL_VFME), flag(w, PCI_IOV_CTRL_VFMIE), flag(w, PCI_IOV_CTRL_MSE), flag(w, PCI_IOV_CTRL_ARI), flag(w, PCI_IOV_CTRL_VF_10BIT_TAG_REQ_EN));
  w = self.w(d, wh + PCI_IOV_STATUS);
  pf!("\t\tIOVSta:\tMigration%c\n", flag(w, PCI_IOV_STATUS_MS));
  w = self.w(d, wh + PCI_IOV_INITIALVF);
  pf!("\t\tInitial VFs: %d, ", w);
  w = self.w(d, wh + PCI_IOV_TOTALVF);
  pf!("Total VFs: %d, ", w);
  w = self.w(d, wh + PCI_IOV_NUMVF);
  pf!("Number of VFs: %d, ", w);
  b = self.b(d, wh + PCI_IOV_FDL);
  pf!("Function Dependency Link: %02x\n", b);
  w = self.w(d, wh + PCI_IOV_OFFSET);
  pf!("\t\tVF offset: %d, ", w);
  w = self.w(d, wh + PCI_IOV_STRIDE);
  pf!("stride: %d, ", w);
  w = self.w(d, wh + PCI_IOV_DID);
  pf!("Device ID: %04x\n", w);
  l = self.l(d, wh + PCI_IOV_SUPPS);
  pf!("\t\tSupported Page Size: %08x, ", l);
  l = self.l(d, wh + PCI_IOV_SYSPS);
  pf!("System Page Size: %08x\n", l);

  let mut i: u32 = 0;
  while i < PCI_IOV_NUM_BAR
    {
      let mut addr: u32 = 0;
      let mut typ: u32 = 0;
      let mut h: u32 = 0;
      l = self.l(d, wh + PCI_IOV_BAR_BASE + 4*i);
      if l == 0xffffffff
      {
	l = 0;
      }
      if (l) == 0
      {
	i += 1;
	continue;
      }
      pf!("\t\tRegion %d: Memory at ", i);
      addr = (l as u64 & PCI_ADDR_MEM_MASK) as u32;
      typ = l & PCI_BASE_ADDRESS_MEM_TYPE_MASK;
      if typ == PCI_BASE_ADDRESS_MEM_TYPE_64
	{
	  i += 1;
	  h = self.l(d, wh + PCI_IOV_BAR_BASE + (i*4));
	  pf!("%08x", h);
	}
      pf!("%08x (%s-bit, %sprefetchable)\n", addr, if (typ == PCI_BASE_ADDRESS_MEM_TYPE_32) { "32" } else { "64" }, if (l & PCI_BASE_ADDRESS_MEM_PREFETCH) != 0 { "" } else { "non-" });
      i += 1;
    }

  l = self.l(d, wh + PCI_IOV_MSAO);
  pf!("\t\tVF Migration: offset: %08x, BIR: %x\n", PCI_IOV_MSA_OFFSET(l), PCI_IOV_MSA_BIR(l));
}

    pub fn cap_multicast(&mut self, d: usize, mut wh: u32, mut typ: u32)
{
  let mut w: u32 = 0;
  let mut l: u32 = 0;
  let mut bar: u64 = 0; let mut rcv: u64 = 0; let mut block: u64 = 0;

  pf!("Multicast\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_MCAST_CAP, 0x30)
  {
    return;
  }

  w = self.w(d, wh + PCI_MCAST_CAP);
  pf!("\t\tMcastCap: MaxGroups %d", PCI_MCAST_CAP_MAX_GROUP(w) + 1);
  if typ == PCI_EXP_TYPE_ENDPOINT || typ == PCI_EXP_TYPE_ROOT_INT_EP
  {
    pf!(", WindowSz %d (%d bytes)", PCI_MCAST_CAP_WIN_SIZE(w), 1 << PCI_MCAST_CAP_WIN_SIZE(w));
  }
  if typ == PCI_EXP_TYPE_ROOT_PORT || typ == PCI_EXP_TYPE_UPSTREAM || typ == PCI_EXP_TYPE_DOWNSTREAM
  {
    pf!(", ECRCRegen%c\n", flag(w, PCI_MCAST_CAP_ECRC));
  }
  w = self.w(d, wh + PCI_MCAST_CTRL);
  pf!("\t\tMcastCtl: NumGroups %d, Enable%c\n", PCI_MCAST_CTRL_NUM_GROUP(w) + 1, flag(w, PCI_MCAST_CTRL_ENABLE));
  bar = self.l(d, wh + PCI_MCAST_BAR) as u64;
  l = self.l(d, wh + PCI_MCAST_BAR + 4);
  bar |= (l as u64) << 32;
  pf!("\t\tMcastBAR: IndexPos %d, BaseAddr %016llx\n", PCI_MCAST_BAR_INDEX_POS(bar as u32), bar & PCI_MCAST_BAR_MASK);
  rcv = self.l(d, wh + PCI_MCAST_RCV) as u64;
  l = self.l(d, wh + PCI_MCAST_RCV + 4);
  rcv |= (l as u64) << 32;
  pf!("\t\tMcastReceiveVec:      %016llx\n", rcv);
  block = self.l(d, wh + PCI_MCAST_BLOCK) as u64;
  l = self.l(d, wh + PCI_MCAST_BLOCK + 4);
  block |= (l as u64) << 32;
  pf!("\t\tMcastBlockAllVec:     %016llx\n", block);
  block = self.l(d, wh + PCI_MCAST_BLOCK_UNTRANS) as u64;
  l = self.l(d, wh + PCI_MCAST_BLOCK_UNTRANS + 4);
  block |= (l as u64) << 32;
  pf!("\t\tMcastBlockUntransVec: %016llx\n", block);

  if typ == PCI_EXP_TYPE_ENDPOINT || typ == PCI_EXP_TYPE_ROOT_INT_EP
  {
    return;
  }
  bar = self.l(d, wh + PCI_MCAST_OVL_BAR) as u64;
  l = self.l(d, wh + PCI_MCAST_OVL_BAR + 4);
  bar |= (l as u64) << 32;
  pf!("\t\tMcastOverlayBAR: OverlaySize %d ", PCI_MCAST_OVL_SIZE(bar as u32));
  if PCI_MCAST_OVL_SIZE(bar as u32) >= 6
  {
    pf!("(%d bytes)", 1i32.wrapping_shl(PCI_MCAST_OVL_SIZE(bar as u32)));
  }
  else
  {
    pf!("(disabled)");
  }
  pf!(", BaseAddr %016llx\n", bar & PCI_MCAST_OVL_MASK);
}

    pub fn cap_vc(&mut self, d: usize, mut wh: u32)
{
  let mut cr1: u32 = 0; let mut cr2: u32 = 0;
  let mut ctrl: u32 = 0; let mut status: u32 = 0;
  let mut evc_cnt: u32 = 0;
  let mut arb_table_pos: u32 = 0;
  let mut i: u32 = 0; let mut j: u32 = 0;
  let ref_clocks: [&str; 1] = ["100ns"];
  let arb_selects: [&str; 8] = [ "Fixed", "WRR32", "WRR64", "WRR128", "??4", "??5", "??6", "??7" ];
  let vc_arb_selects: [&str; 8] = [ "Fixed", "WRR32", "WRR64", "WRR128", "TWRR128", "WRR256", "??6", "??7" ];
  let mut buf = String::new();

  pf!("Virtual Channel\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + 4, 0x1c - 4)
  {
    return;
  }

  cr1 = self.l(d, wh + PCI_VC_PORT_REG1);
  cr2 = self.l(d, wh + PCI_VC_PORT_REG2);
  ctrl = self.w(d, wh + PCI_VC_PORT_CTRL);
  status = self.w(d, wh + PCI_VC_PORT_STATUS);

  evc_cnt = BITS(cr1, 0, 3);
  pf!("\t\tCaps:\tLPEVC=%d RefClk=%s PATEntryBits=%d\n", BITS(cr1, 4, 3), &TABLE(&ref_clocks, BITS(cr1, 8, 2)), 1 << BITS(cr1, 10, 2));

  pf!("\t\tArb:");
  for i in 0..8
  {
    if !arb_selects[i as usize].starts_with('?') || (cr2 & (1 << i)) != 0
    {
      pf!("%c%s%c", (if (i) != 0 { ' ' } else { '\t' }), arb_selects[i as usize], flag(cr2, 1 << i));
    }
  }
  arb_table_pos = BITS(cr2, 24, 8);

  pf!("\n\t\tCtrl:\tArbSelect=%s\n", &TABLE(&arb_selects, BITS(ctrl, 1, 3)));
  pf!("\t\tStatus:\tInProgress%c\n", flag(status, 1));

  if (arb_table_pos) != 0
    {
      arb_table_pos = wh + 16*arb_table_pos;
      pf!("\t\tPort Arbitration Table [%x] <?>\n", arb_table_pos);
    }

  for i in 0..=evc_cnt
    {
      let mut pos: u32 = wh + PCI_VC_RES_CAP + 12*i;
      let mut rcap: u32 = 0; let mut rctrl: u32 = 0;
      let mut rstatus: u32 = 0;
      let mut pat_pos: u32 = 0;

      pf!("\t\tVC%d:\t", i);
      if !self.config_fetch(d, pos, 12)
	{
	  pf!("<unreadable>\n");
	  continue;
	}
      rcap = self.l(d, pos);
      rctrl = self.l(d, pos+4);
      rstatus = self.w(d, pos+10);

      pat_pos = BITS(rcap, 24, 8);
      pf!("Caps:\tPATOffset=%02x MaxTimeSlots=%d RejSnoopTrans%c\n", pat_pos, BITS(rcap, 16, 7) + 1, flag(rcap, 1 << 15));

      pf!("\t\t\tArb:");
      for j in 0..8
      {
	if !vc_arb_selects[j as usize].starts_with('?') || (rcap & (1 << j)) != 0
	{
	  pf!("%c%s%c", (if (j) != 0 { ' ' } else { '\t' }), vc_arb_selects[j], flag(rcap, 1 << j));
	}
      }

      pf!("\n\t\t\tCtrl:\tEnable%c ID=%d ArbSelect=%s TC/VC=%02x\n", flag(rctrl, 1 << 31), BITS(rctrl, 24, 3), &TABLE(&vc_arb_selects, BITS(rctrl, 17, 3)), BITS(rctrl, 0, 8));

      pf!("\t\t\tStatus:\tNegoPending%c InProgress%c\n", flag(rstatus, 2), flag(rstatus, 1));

      if (pat_pos) != 0
      {
	pf!("\t\t\tPort Arbitration Table <?>\n");
      }
    }
}

    pub fn cap_rclink(&mut self, d: usize, mut wh: u32)
{
  let mut esd: u32 = 0;
  let mut num_links: u32 = 0;
  let mut i: u32 = 0;
  let elt_types: [&str; 3] = [ "Config", "Egress", "Internal" ];
  let mut buf = String::new();

  pf!("Root Complex Link\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + 4, PCI_RCLINK_LINK1 - 4)
  {
    return;
  }

  esd = self.l(d, wh + PCI_RCLINK_ESD);
  num_links = BITS(esd, 8, 8);
  pf!("\t\tDesc:\tPortNumber=%02x ComponentID=%02x EltType=%s\n", BITS(esd, 24, 8), BITS(esd, 16, 8), &TABLE(&elt_types, BITS(esd, 0, 8)));

  for i in 0..num_links
    {
      let mut pos: u32 = wh + PCI_RCLINK_LINK1 + i*PCI_RCLINK_LINK_SIZE;
      let mut desc: u32 = 0;
      let mut addr_lo: u32 = 0; let mut addr_hi: u32 = 0;

      pf!("\t\tLink%d:\t", i);
      if !self.config_fetch(d, pos, PCI_RCLINK_LINK_SIZE)
	{
	  pf!("<unreadable>\n");
	  return;
	}
      desc = self.l(d, pos + PCI_RCLINK_LINK_DESC);
      addr_lo = self.l(d, pos + PCI_RCLINK_LINK_ADDR);
      addr_hi = self.l(d, pos + PCI_RCLINK_LINK_ADDR + 4);

      pf!("Desc:\tTargetPort=%02x TargetComponent=%02x AssocRCRB%c LinkType=%s LinkValid%c\n", BITS(desc, 24, 8), BITS(desc, 16, 8), flag(desc, 4), (if (desc & 2) != 0 { "Config" } else { "MemMapped" }), flag(desc, 1));

      if (desc & 2) != 0
	{
	  let mut n: u32 = addr_lo & 7;
	  if (n) == 0
	  {
	    n = 8;
	  }
	  pf!("\t\t\tAddr:\t%02x:%02x.%d  CfgSpace=%08x%08x\n", BITS(addr_lo, 20, n), BITS(addr_lo, 15, 5), BITS(addr_lo, 12, 3), addr_hi, addr_lo);
	}
      else
      {
	pf!("\t\t\tAddr:\t%08x%08x\n", addr_hi, addr_lo);
      }
    }
}

    pub fn cap_rcec(&mut self, d: usize, mut wh: u32)
{
  pf!("Root Complex Event Collector Endpoint Association\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh, 12)
  {
    return;
  }

  let mut hdr: u32 = self.l(d, wh);
  let mut cap_ver: u32 = (PCI_RCEC_EP_CAP_VER(hdr)) as u8 as u32;
  let mut bmap: u32 = self.l(d, wh + PCI_RCEC_RCIEP_BMAP);
  pf!("\t\tRCiEPBitmap: ");
  if (bmap) != 0
    {
      let mut prevmatched: u32 = 0;
      let mut adjcount: u32 = 0;
      let mut prevdev: u32 = 0;
      pf!("RCiEP at Device(s):");
      for dev in 0..32u32
        {
	  if (BITS(bmap, dev, 1)) != 0
	    {
	      if (adjcount) == 0
	      {
	        pf!("%s %u", if (prevmatched) != 0 { "," } else { "" }, dev);
	      }
	      adjcount += 1;
	      prevdev=dev;
	      prevmatched=1;
            }
	  else
	    {
	      if adjcount > 1
	      {
	        pf!("-%u", prevdev);
	      }
	      adjcount=0;
            }
        }
   }
  else
  {
    pf!("%s", if (self.verbose > 2) { "00000000 [none]" } else { "[none]" });
  }
  pf!("\n");

  if cap_ver < PCI_RCEC_BUSN_REG_VER
  {
    return;
  }

  let mut busn: u32 = self.l(d, wh + PCI_RCEC_BUSN_REG);
  let mut lastbusn: u32 = (BITS(busn, 16, 8)) as u8 as u32;
  let mut nextbusn: u32 = (BITS(busn, 8, 8)) as u8 as u32;
  if (lastbusn == 0x00) && (nextbusn == 0xff)
  {
    pf!("\t\tAssociatedBusNumbers: %s\n", if (self.verbose > 2) { "ff-00 [none]" } else { "[none]" });
  }
  else
  {
    pf!("\t\tAssociatedBusNumbers: %02x-%02x\n", nextbusn, lastbusn );
  }
}

    pub fn cap_lmr(&mut self, d: usize, mut wh: u32)
{
  pf!("Lane Margining at the Receiver\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh, 8)
  {
    return;
  }

  let mut port_caps: u32 = (self.w(d, wh + PCI_LMR_CAPS)) as u16 as u32;
  let mut port_status: u32 = (self.w(d, wh + PCI_LMR_PORT_STS)) as u16 as u32;
  pf!("\t\tPortCap: Uses Driver%c\n", flag(port_caps, PCI_LMR_CAPS_DRVR));
  pf!("\t\tPortSta: MargReady%c MargSoftReady%c\n", flag(port_status, PCI_LMR_PORT_STS_READY), flag(port_status, PCI_LMR_PORT_STS_SOFT_READY));
}

    pub fn cap_phy_16gt(&mut self, d: usize, mut wh: u32)
{
  pf!("Physical Layer 16.0 GT/s\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_16GT_CAP, 0x18)
  {
    pf!("\t\t<unreadable>\n");
    return;
  }

  let mut status: u32 = self.l(d, wh + PCI_16GT_STATUS);
  pf!("\t\tPhy16Sta: EquComplete%c EquPhase1%c EquPhase2%c EquPhase3%c LinkEquRequest%c\n", flag(status, PCI_16GT_STATUS_EQU_COMP), flag(status, PCI_16GT_STATUS_EQU_PHASE1), flag(status, PCI_16GT_STATUS_EQU_PHASE2), flag(status, PCI_16GT_STATUS_EQU_PHASE3), flag(status, PCI_16GT_STATUS_EQU_REQ));
}

    pub fn cap_phy_32gt(&mut self, d: usize, mut wh: u32)
{
  let mod_ts_modes: &[&str] = &["PCI Express", "Training Set Messages", "Alternate Protocol Negotiation"];
  let enh_link_ctl: &[&str] = &["Full Equalization required", "Equalization bypass to highest rate support", "No Equalization Needed", "Modified TS1/TS2 Ordered Sets supported"];
  let mut buf = String::new();

  pf!("Physical Layer 32.0 GT/s\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_32GT_CAP, 0x1C)
  {
    pf!("\t\t<unreadable>\n");
    return;
  }

  let mut cap: u32 = self.l(d, wh + PCI_32GT_CAP);
  let mut ctl: u32 = self.l(d, wh + PCI_32GT_CTL);
  let mut status: u32 = self.l(d, wh + PCI_32GT_STATUS);
  pf!("\t\tPhy32Cap: EqualizationBypass%c NoEqualizationNeeded%c\n\t\t\t  ModTsMode0%c ModTsMode1%c ModTsMode2%c\n", flag(cap, PCI_32GT_CAP_EQU_BYPASS), flag(cap, PCI_32GT_CAP_NO_EQU_NEEDED), flag(cap, PCI_32GT_CAP_MOD_TS_MODE_0), flag(cap, PCI_32GT_CAP_MOD_TS_MODE_1), flag(cap, PCI_32GT_CAP_MOD_TS_MODE_2));

  pf!("\t\tPhy32Ctl: EqualizationBypassDis%c NoEqualizationNeededDis%c\n\t\t\t  Modified TS Usage Mode: %s\n", flag(ctl, PCI_32GT_CTL_EQU_BYPASS_DIS), flag(ctl, PCI_32GT_CTL_NO_EQU_NEEDED_DIS), &TABLE(&mod_ts_modes, PCI_32GT_CTL_MOD_TS_MODE(ctl)));

  pf!("\t\tPhy32Sta: EquComplete%c EquPhase1%c EquPhase2%c EquPhase3%c LinkEquRequest%c\n\t\t\t  Received Enhanced Link Behavior Control: %s\n\t\t\t  ModTsRecv%c TxPrecodeOn%c TxPrecodeReq%c NoEqualizationNeededRecv%c\n", flag(status, PCI_32GT_STATUS_EQU_COMP), flag(status, PCI_32GT_STATUS_EQU_PHASE1), flag(status, PCI_32GT_STATUS_EQU_PHASE2), flag(status, PCI_32GT_STATUS_EQU_PHASE3), flag(status, PCI_32GT_STATUS_EQU_REQ), &TABLE(&enh_link_ctl, PCI_32GT_STATUS_RCV_ENH_LINK(status)), flag(status, PCI_32GT_STATUS_MOD_TS), flag(status, PCI_32GT_STATUS_TX_PRE_ON), flag(status, PCI_32GT_STATUS_TX_PRE_REQ), flag(status, PCI_32GT_STATUS_NO_EQU));
}

    pub fn cap_phy_64gt(&mut self, d: usize, mut wh: u32)
{
  pf!("Physical Layer 64.0 GT/s\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_64GT_CAP, 0x0C)
  {
    pf!("\t\t<unreadable>\n");
    return;
  }

  let mut status: u32 = self.l(d, wh + PCI_64GT_STATUS);
  pf!("\t\tPhy64Sta: EquComplete%c EquPhase1%c EquPhase2%c EquPhase3%c LinkEquRequest%c\n\t\t\t  TxPrecodeOn%c TxPrecodeReq%c NoEqualizationNeededRecv%c\n", flag(status, PCI_64GT_STATUS_EQU_COMP), flag(status, PCI_64GT_STATUS_EQU_PHASE1), flag(status, PCI_64GT_STATUS_EQU_PHASE2), flag(status, PCI_64GT_STATUS_EQU_PHASE3), flag(status, PCI_64GT_STATUS_EQU_REQ), flag(status, PCI_64GT_STATUS_TX_PRE_ON), flag(status, PCI_64GT_STATUS_TX_PRE_REQ), flag(status, PCI_64GT_STATUS_NO_EQU));
}

    pub fn cxl_range(&mut self, base: u64, mut size: u64, n: u32)
{
  let interleave: &[u32] = &[0, 256, 4096, 512, 1024, 2048, 8192, 16384];
  let typ: &[&str] = &["Volatile", "Non-volatile", "CDAT"];
  let class: &[&str] = &["DRAM", "Storage", "CDAT"];
  let mut w: u32 = 0;

  w = (size as u32);

  size &= !0x0fffffff;

  pf!("\t\tRange%d: %016llx-%016llx [size=0x%llx]\n", n, base, base + size - 1, size);
  pf!("\t\t\tValid%c Active%c Type=%s Class=%s interleave=%d timeout=%ds\n", flag(w, PCI_CXL_RANGE_VALID), flag(w, PCI_CXL_RANGE_ACTIVE), typ.get(PCI_CXL_RANGE_TYPE(w) as usize).copied().unwrap_or("?"), class.get(PCI_CXL_RANGE_CLASS(w) as usize).copied().unwrap_or("?"), interleave[(PCI_CXL_RANGE_INTERLEAVE(w)) as usize], 1 << (PCI_CXL_RANGE_TIMEOUT(w) * 2));
}

    pub fn dvsec_cxl_device(&mut self, d: usize, mut rev: u32, mut wh: u32, mut len: u32)
{
  let mut cache_size: u32 = 0; let mut cache_unit_size: u32 = 0;
  let mut range_base: u64 = 0; let mut range_size: u64 = 0;
  let mut w: u32 = 0;

  
  if rev == 0
  {
    return;
  }

  if rev >= 1 && len >= PCI_CXL_DEV_LEN
    {
      w = self.w(d, wh + PCI_CXL_DEV_CAP);
      pf!("\t\tCXLCap:\tCache%c IO%c Mem%c MemHWInit%c HDMCount %d Viral%c\n", flag(w, PCI_CXL_DEV_CAP_CACHE), flag(w, PCI_CXL_DEV_CAP_IO), flag(w, PCI_CXL_DEV_CAP_MEM), flag(w, PCI_CXL_DEV_CAP_MEM_HWINIT), PCI_CXL_DEV_CAP_HDM_CNT(w), flag(w, PCI_CXL_DEV_CAP_VIRAL));

      w = self.w(d, wh + PCI_CXL_DEV_CTRL);
      pf!("\t\tCXLCtl:\tCache%c IO%c Mem%c CacheSFCov %d CacheSFGran %d CacheClean%c Viral%c\n", flag(w, PCI_CXL_DEV_CTRL_CACHE), flag(w, PCI_CXL_DEV_CTRL_IO), flag(w, PCI_CXL_DEV_CTRL_MEM), PCI_CXL_DEV_CTRL_CACHE_SF_COV(w), PCI_CXL_DEV_CTRL_CACHE_SF_GRAN(w), flag(w, PCI_CXL_DEV_CTRL_CACHE_CLN), flag(w, PCI_CXL_DEV_CTRL_VIRAL));

      w = self.w(d, wh + PCI_CXL_DEV_STATUS);
      pf!("\t\tCXLSta:\tViral%c\n", flag(w, PCI_CXL_DEV_STATUS_VIRAL));

      w = self.w(d, wh + PCI_CXL_DEV_CTRL2);
      pf!("\t\tCXLCtl2:\tDisableCaching%c InitCacheWB&Inval%c InitRst%c RstMemClrEn%c", flag(w, PCI_CXL_DEV_CTRL2_DISABLE_CACHING), flag(w, PCI_CXL_DEV_CTRL2_INIT_WB_INVAL), flag(w, PCI_CXL_DEV_CTRL2_INIT_CXL_RST), flag(w, PCI_CXL_DEV_CTRL2_INIT_CXL_RST_CLR_EN));
      if rev >= 2
      {
	  pf!(" DesiredVolatileHDMStateAfterHotReset%c", flag(w, PCI_CXL_DEV_CTRL2_INIT_CXL_HDM_STATE_HOTRST));
      }
      pf!("\n");

      w = self.w(d, wh + PCI_CXL_DEV_STATUS2);
      pf!("\t\tCXLSta2:\tResetComplete%c ResetError%c PMComplete%c\n", flag(w, PCI_CXL_DEV_STATUS_RC), flag(w,PCI_CXL_DEV_STATUS_RE), flag(w, PCI_CXL_DEV_STATUS_PMC));

      w = self.w(d, wh + PCI_CXL_DEV_CAP2);
      pf!("\t\tCXLCap2:\t");
      cache_unit_size = BITS(w, 0, 4);
      cache_size = BITS(w, 8, 8);
      match cache_unit_size
	{
          PCI_CXL_DEV_CAP2_CACHE_1M => {
	  pf!("Cache Size: %08x\n", cache_size * (1<<20));
          }
          PCI_CXL_DEV_CAP2_CACHE_64K => {
	  pf!("Cache Size: %08x\n", cache_size * (64<<10));
          }
          PCI_CXL_DEV_CAP2_CACHE_UNK => {
	  pf!("Cache Size Not Reported\n");
          }
          _ => {
	  pf!("Cache Size: %d of unknown unit size (%d)\n", cache_size, cache_unit_size);
          }
	}

      range_size = (self.l(d, wh + PCI_CXL_DEV_RANGE1_SIZE_HI) as u64) << 32;
      range_size |= self.l(d, wh + PCI_CXL_DEV_RANGE1_SIZE_LO) as u64;
      range_base = (self.l(d, wh + PCI_CXL_DEV_RANGE1_BASE_HI) as u64) << 32;
      range_base |= self.l(d, wh + PCI_CXL_DEV_RANGE1_BASE_LO) as u64;
      self.cxl_range(range_base, range_size, 1);

      range_size = (self.l(d, wh + PCI_CXL_DEV_RANGE2_SIZE_HI) as u64) << 32;
      range_size |= self.l(d, wh + PCI_CXL_DEV_RANGE2_SIZE_LO) as u64;
      range_base = (self.l(d, wh + PCI_CXL_DEV_RANGE2_BASE_HI) as u64) << 32;
      range_base |= self.l(d, wh + PCI_CXL_DEV_RANGE2_BASE_LO) as u64;
      self.cxl_range(range_base, range_size, 2);
    }

  if rev >= 2 && len >= PCI_CXL_DEV_LEN_REV2
    {
      w = self.w(d, wh + PCI_CXL_DEV_CAP3);
      pf!("\t\tCXLCap3:\tDefaultVolatile HDM State After:\tColdReset%c WarmReset%c HotReset%c HotResetConfigurability%c\n", flag(w, PCI_CXL_DEV_CAP3_HDM_STATE_RST_COLD), flag(w, PCI_CXL_DEV_CAP3_HDM_STATE_RST_WARM), flag(w, PCI_CXL_DEV_CAP3_HDM_STATE_RST_HOT), flag(w, PCI_CXL_DEV_CAP3_HDM_STATE_RST_HOT_CFG));
    }

  if len > PCI_CXL_DEV_LEN_REV2
  {
    pf!("\t\t<?>\n");
  }
}

    pub fn dvsec_cxl_port(&mut self, d: usize, mut wh: u32, mut len: u32)
{
  let mut w: u32 = 0; let mut m1: u32 = 0; let mut m2: u32 = 0;
  let mut b1: u32 = 0; let mut b2: u32 = 0;

  if len < PCI_CXL_PORT_EXT_LEN
  {
    return;
  }

  w = self.w(d, wh + PCI_CXL_PORT_EXT_STATUS);
  pf!("\t\tCXLPortSta:\tPMComplete%c\n", flag(w, PCI_CXL_PORT_EXT_STATUS));

  w = self.w(d, wh + PCI_CXL_PORT_CTRL);
  pf!("\t\tCXLPortCtl:\tUnmaskSBR%c UnmaskLinkDisable%c AltMem%c AltBME%c ViralEnable%c\n", flag(w, PCI_CXL_PORT_UNMASK_SBR), flag(w, PCI_CXL_PORT_UNMASK_LINK), flag(w, PCI_CXL_PORT_ALT_MEMORY), flag(w, PCI_CXL_PORT_ALT_BME), flag(w, PCI_CXL_PORT_VIRAL_EN));

  b1 = self.b(d, wh + PCI_CXL_PORT_ALT_BUS_BASE);
  b2 = self.b(d, wh + PCI_CXL_PORT_ALT_BUS_LIMIT);
  pf!("\t\tAlternateBus:\t%02x-%02x\n", b1, b2);
  m1 = self.w(d, wh + PCI_CXL_PORT_ALT_MEM_BASE);
  m2 = self.w(d, wh + PCI_CXL_PORT_ALT_MEM_LIMIT);
  pf!("\t\tAlternateBus:\t%04x-%04x\n", m1, m2);
}

    pub fn dvsec_cxl_register_locator(&mut self, d: usize, mut wh: u32, mut len: u32)
{
  let id_names: &[&str] = &["empty", "component registers", "BAR virtualization", "CXL device registers", "CPMU registers",];

  let mut i: u32 = 0;
  loop
    {
      let mut pos: u32 = wh + PCI_CXL_RL_BLOCK1_LO + 8*i;
      i += 1;
      if pos + 7 >= wh + len
      {
	break;
      }

      let mut lo: u32 = self.l(d, pos);
      let mut hi: u32 = self.l(d, pos + 4);
      let mut bir: u32 = BITS(lo, 0, 3);
      let mut block_id: u32 = BITS(lo, 8, 8);
      let base: u64 = ((BITS(lo, 16, 16) << 16) as u64) | ((hi as u64) << 32);

      if (block_id) == 0
      {
	continue;
      }

      let mut id_name: &str = "";
      if (block_id as usize) < id_names.len()
      {
	id_name = id_names[(block_id) as usize];
      }
      else if block_id == 0xff
      {
	id_name = "vendor-specific";
      }
      else
      {
	id_name = "<?>";
      }

      pf!("\t\tBlock%d: BIR: bar%d, ID: %s, offset: %016llx\n", i, bir, id_name, base);
    }
}

    pub fn dvsec_cxl_gpf_device(&mut self, d: usize, mut wh: u32)
{
  let mut l: u32 = 0;
  let mut w: u32 = 0; let mut duration: u32 = 0;
  let mut time_base: u32 = 0; let mut time_scale: u32 = 0;

  w = self.w(d, wh + PCI_CXL_GPF_DEV_PHASE2_DUR);
  time_base = BITS(w, 0, 4);
  time_scale = BITS(w, 8, 4);

  match time_scale
    {
      PCI_CXL_GPF_DEV_100US | PCI_CXL_GPF_DEV_100MS => {
        duration = time_base * 100;
      }
      PCI_CXL_GPF_DEV_10US | PCI_CXL_GPF_DEV_10MS | PCI_CXL_GPF_DEV_10S => {
        duration = time_base * 10;
      }
      PCI_CXL_GPF_DEV_1US | PCI_CXL_GPF_DEV_1MS | PCI_CXL_GPF_DEV_1S => {
        duration = time_base;
      }
      _ => {
        pf!("\t\tReserved time scale encoding %x\n", time_scale);
        duration = time_base;
      }
    }

  pf!("\t\tGPF Phase 2 Duration: %u%s\n", duration, if (time_scale < PCI_CXL_GPF_DEV_1MS) { "us" } else { if (time_scale < PCI_CXL_GPF_DEV_1S) { "ms" } else { if (time_scale <= PCI_CXL_GPF_DEV_10S) { "s" } else { "<?>" } } });

  l = self.l(d, wh + PCI_CXL_GPF_DEV_PHASE2_POW);
  pf!("\t\tGPF Phase 2 Power: %umW\n", l);
}

    pub fn dvsec_cxl_gpf_port(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0; let mut timeout: u32 = 0;
  let mut time_base: u32 = 0; let mut time_scale: u32 = 0;

  w = self.w(d, wh + PCI_CXL_GPF_PORT_PHASE1_CTRL);
  time_base = BITS(w, 0, 4);
  time_scale = BITS(w, 8, 4);

  match time_scale
    {
      PCI_CXL_GPF_PORT_100US | PCI_CXL_GPF_PORT_100MS => {
        timeout = time_base * 100;
      }
      PCI_CXL_GPF_PORT_10US | PCI_CXL_GPF_PORT_10MS | PCI_CXL_GPF_PORT_10S => {
        timeout = time_base * 10;
      }
      PCI_CXL_GPF_PORT_1US | PCI_CXL_GPF_PORT_1MS | PCI_CXL_GPF_PORT_1S => {
        timeout = time_base;
      }
      _ => {
        pf!("\t\tReserved time scale encoding %x\n", time_scale);
        timeout = time_base;
      }
    }

  pf!("\t\tGPF Phase 1 Timeout: %d%s\n", timeout, if (time_scale < PCI_CXL_GPF_PORT_1MS) { "us" } else { if (time_scale < PCI_CXL_GPF_PORT_1S) { "ms" } else { if (time_scale <= PCI_CXL_GPF_PORT_10S) { "s" } else { "<?>" } } });

  w = self.w(d, wh + PCI_CXL_GPF_PORT_PHASE2_CTRL);
  time_base = BITS(w, 0, 4);
  time_scale = BITS(w, 8, 4);

  match time_scale
    {
      PCI_CXL_GPF_PORT_100US | PCI_CXL_GPF_PORT_100MS => {
        timeout = time_base * 100;
      }
      PCI_CXL_GPF_PORT_10US | PCI_CXL_GPF_PORT_10MS | PCI_CXL_GPF_PORT_10S => {
        timeout = time_base * 10;
      }
      PCI_CXL_GPF_PORT_1US | PCI_CXL_GPF_PORT_1MS | PCI_CXL_GPF_PORT_1S => {
        timeout = time_base;
      }
      _ => {
        pf!("\t\tReserved time scale encoding %x\n", time_scale);
        timeout = time_base;
      }
    }

  pf!("\t\tGPF Phase 2 Timeout: %d%s\n", timeout, if (time_scale < PCI_CXL_GPF_PORT_1MS) { "us" } else { if (time_scale < PCI_CXL_GPF_PORT_1S) { "ms" } else { if (time_scale <= PCI_CXL_GPF_PORT_10S) { "s" } else { "<?>" } } });
}

    pub fn dvsec_cxl_flex_bus(&mut self, d: usize, mut wh: u32, mut rev: u32, mut len: u32)
{
  let mut w: u32 = 0;
  let mut l: u32 = 0; let mut data: u32 = 0;

  match rev
  {
      0 => {
      if len != PCI_CXL_FB_MOD_TS_DATA
      {
        pf!("\t\t<Wrong length for Revision %d>\n", rev);
      }
      }
      1 => {
      if len != PCI_CXL_FB_PORT_CAP2
      {
        pf!("\t\t<Wrong length for Revision %d>\n", rev);
      }
      }
      2 => {
      if len != PCI_CXL_FB_NEXT_UNSUPPORTED
      {
        pf!("\t\t<Wrong length for Revision %d>\n", rev);
      }
      }
      _ => {
      }
  }

  w = self.w(d, wh + PCI_CXL_FB_PORT_CAP);
  pf!("\t\tFBCap:\tCache%c IO%c Mem%c 68BFlit%c MltLogDev%c", flag(w, PCI_CXL_FB_CAP_CACHE), flag(w, PCI_CXL_FB_CAP_IO), flag(w, PCI_CXL_FB_CAP_MEM), flag(w, PCI_CXL_FB_CAP_68B_FLIT), flag(w, PCI_CXL_FB_CAP_MULT_LOG_DEV));

  if rev > 1
  {
    pf!(" 256BFlit%c PBRFlit%c", flag(w, PCI_CXL_FB_CAP_256B_FLIT), flag(w, PCI_CXL_FB_CAP_PBR_FLIT));
  }

  w = self.w(d, wh + PCI_CXL_FB_PORT_CTRL);
  pf!("\n\t\tFBCtl:\tCache%c IO%c Mem%c SynHdrByp%c DrftBuf%c 68BFlit%c MltLogDev%c RCD%c Retimer1%c Retimer2%c", flag(w, PCI_CXL_FB_CTRL_CACHE), flag(w, PCI_CXL_FB_CTRL_IO), flag(w, PCI_CXL_FB_CTRL_MEM), flag(w, PCI_CXL_FB_CTRL_SYNC_HDR_BYP), flag(w, PCI_CXL_FB_CTRL_DRFT_BUF), flag(w, PCI_CXL_FB_CTRL_68B_FLIT), flag(w, PCI_CXL_FB_CTRL_MULT_LOG_DEV), flag(w, PCI_CXL_FB_CTRL_RCD), flag(w, PCI_CXL_FB_CTRL_RETIMER1), flag(w, PCI_CXL_FB_CTRL_RETIMER2));

  if rev > 1
  {
    pf!(" 256BFlit%c PBRFlit%c", flag(w, PCI_CXL_FB_CTRL_256B_FLIT), flag(w, PCI_CXL_FB_CTRL_PBR_FLIT));
  }

  w = self.w(d, wh + PCI_CXL_FB_PORT_STATUS);
  pf!("\n\t\tFBSta:\tCache%c IO%c Mem%c SynHdrByp%c DrftBuf%c 68BFlit%c MltLogDev%c", flag(w, PCI_CXL_FB_STAT_CACHE), flag(w, PCI_CXL_FB_STAT_IO), flag(w, PCI_CXL_FB_STAT_MEM), flag(w, PCI_CXL_FB_STAT_SYNC_HDR_BYP), flag(w, PCI_CXL_FB_STAT_DRFT_BUF), flag(w, PCI_CXL_FB_STAT_68B_FLIT), flag(w, PCI_CXL_FB_STAT_MULT_LOG_DEV));

  if rev > 1
  {
    pf!(" 256BFlit%c PBRFlit%c", flag(w, PCI_CXL_FB_STAT_256B_FLIT), flag(w, PCI_CXL_FB_STAT_PBR_FLIT));
  }
  pf!("\n");

  if rev >= 1
    {
      l = self.l(d, wh + PCI_CXL_FB_MOD_TS_DATA);
      data = BITS(l, 0, 24);
      pf!("\t\tFBModTS:\tReceived FB Data: %06x\n", data);
    }

  if rev >= 2
    {
      let mut nop: u32 = 0;

      l = self.l(d, wh + PCI_CXL_FB_PORT_CAP2);
      pf!("\t\tFBCap2:\tNOPHint%c\n", flag(l, PCI_CXL_FB_CAP2_NOP_HINT));

      l = self.l(d, wh + PCI_CXL_FB_PORT_CTRL2);
      pf!("\t\tFBCtl2:\tNOPHint%c\n", flag(l, PCI_CXL_FB_CTRL2_NOP_HINT));

      l = self.l(d, wh + PCI_CXL_FB_PORT_STATUS2);
      nop = BITS(l, 0, 2);
      pf!("\t\tFBSta2:\tNOPHintInfo: %x\n", nop);
    }

  if len > PCI_CXL_FB_LEN
  {
    pf!("\t\t<?>\n");
  }
}

    pub fn dvsec_cxl_mld(&mut self, d: usize, mut wh: u32)
{
  let mut w: u32 = 0;

  w = self.w(d, wh + PCI_CXL_MLD_NUM_LD);

  
  if (w) != 0 && w <= PCI_CXL_MLD_MAX_LD
  {
    pf!("\t\tNumLogDevs: %d\n", w);
  }
}

    pub fn dvsec_cxl_function_map(&mut self, d: usize, mut wh: u32)
{

  pf!("\t\tFuncMap 0: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_0)));

  pf!("\t\tFuncMap 1: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_1)));

  pf!("\t\tFuncMap 2: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_2)));

  pf!("\t\tFuncMap 3: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_3)));

  pf!("\t\tFuncMap 4: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_4)));

  pf!("\t\tFuncMap 5: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_5)));

  pf!("\t\tFuncMap 6: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_6)));

  pf!("\t\tFuncMap 7: %08x\n", (self.w(d, wh + PCI_CXL_FUN_MAP_REG_7)));
}

    pub fn cap_dvsec_cxl(&mut self, d: usize, mut id: u32, mut rev: u32, mut wh: u32, mut len: u32)
{
  pf!(": CXL\n");
  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh, len)
  {
    return;
  }

  match id
    {
      0 => {
      pf!("\t\tPCIe DVSEC for CXL Devices\n");
      self.dvsec_cxl_device(d, rev, wh, len);
      }
      2 => {
      pf!("\t\tNon-CXL Function Map DVSEC\n");
      self.dvsec_cxl_function_map(d, wh);
      }
      3 => {
      pf!("\t\tCXL Extensions DVSEC for Ports\n");
      self.dvsec_cxl_port(d, wh, len);
      }
      4 => {
      pf!("\t\tGPF DVSEC for CXL Ports\n");
      self.dvsec_cxl_gpf_port(d, wh);
      }
      5 => {
      pf!("\t\tGPF DVSEC for CXL Devices\n");
      self.dvsec_cxl_gpf_device(d, wh);
      }
      7 => {
      pf!("\t\tPCIe DVSEC for Flex Bus Port\n");
      self.dvsec_cxl_flex_bus(d, wh, rev, len);
      }
      8 => {
      pf!("\t\tRegister Locator DVSEC\n");
      self.dvsec_cxl_register_locator(d, wh, len);
      }
      9 => {
      pf!("\t\tMLD DVSEC\n");
      self.dvsec_cxl_mld(d, wh);
      }
      0xa => {
      pf!("\t\tPCIe DVSEC for Test Capability <?>\n");
      }
      _ => {
      pf!("\t\tUnknown ID %04x\n", id);
      }
    }
}

    pub fn cap_dvsec(&mut self, d: usize, mut wh: u32)
{
  pf!("Designated Vendor-Specific: ");
  if !self.config_fetch(d, wh + PCI_DVSEC_HEADER1, 8)
    {
      pf!("<unreadable>\n");
      return;
    }

  let mut hdr: u32 = self.l(d, wh + PCI_DVSEC_HEADER1);
  let mut vendor: u32 = (BITS(hdr, 0, 16)) as u16 as u32;
  let mut rev: u32 = (BITS(hdr, 16, 4)) as u8 as u32;
  let mut len: u32 = (BITS(hdr, 20, 12)) as u16 as u32;
  let mut id: u32 = (self.l(d, wh + PCI_DVSEC_HEADER2)) as u16 as u32;
  pf!("Vendor=%04x ID=%04x Rev=%d Len=%d", vendor, id, rev, len);
  if vendor == PCI_DVSEC_VENDOR_ID_CXL && len >= 16
  {
    self.cap_dvsec_cxl(d, id, rev, wh, len);
  }
  else
  {
    pf!(" <?>\n");
  }
}

    pub fn cap_evendor(&mut self, d: usize, mut wh: u32)
{
  let mut hdr: u32 = 0;

  pf!("Vendor Specific Information: ");
  if !self.config_fetch(d, wh + PCI_EVNDR_HEADER, 4)
    {
      pf!("<unreadable>\n");
      return;
    }

  hdr = self.l(d, wh + PCI_EVNDR_HEADER);
  pf!("ID=%04x Rev=%d Len=%03x <?>\n", BITS(hdr, 0, 16), BITS(hdr, 16, 4), BITS(hdr, 20, 12));
}

    pub fn l1pm_calc_pwron(&mut self, mut scale: u32, mut value: u32) -> u32
{
  match scale
    {
      0 => {
	return 2 * value;
      } // FALLTHROUGH?
      1 => {
	return 10 * value;
      } // FALLTHROUGH?
      2 => {
	return 100 * value;
      }
      _ => {}
    }
  return !0;
}

    pub fn cap_l1pm(&mut self, d: usize, mut wh: u32)
{
  let mut l1_cap: u32 = 0; let mut val: u32 = 0; let mut scale: u32 = 0;
  let mut time: u32 = 0;

  pf!("L1 PM Substates\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_L1PM_SUBSTAT_CAP, 12)
    {
      pf!("\t\t<unreadable>\n");
      return;
    }

  l1_cap = self.l(d, wh + PCI_L1PM_SUBSTAT_CAP);
  pf!("\t\tL1SubCap: ");
  pf!("PCI-PM_L1.2%c PCI-PM_L1.1%c ASPM_L1.2%c ASPM_L1.1%c L1_PM_Substates%c\n", flag(l1_cap, PCI_L1PM_SUBSTAT_CAP_PM_L12), flag(l1_cap, PCI_L1PM_SUBSTAT_CAP_PM_L11), flag(l1_cap, PCI_L1PM_SUBSTAT_CAP_ASPM_L12), flag(l1_cap, PCI_L1PM_SUBSTAT_CAP_ASPM_L11), flag(l1_cap, PCI_L1PM_SUBSTAT_CAP_L1PM_SUPP));

  if (l1_cap & PCI_L1PM_SUBSTAT_CAP_PM_L12) != 0 || (l1_cap & PCI_L1PM_SUBSTAT_CAP_ASPM_L12) != 0
    {
      pf!("\t\t\t  PortCommonModeRestoreTime=%dus ", BITS(l1_cap, 8, 8));
      time = self.l1pm_calc_pwron(BITS(l1_cap, 16, 2), BITS(l1_cap, 19, 5));
      if time != !0
      {
	pf!("PortTPowerOnTime=%dus\n", time);
      }
      else
      {
	pf!("PortTPowerOnTime=<error>\n");
      }
    }

  val = self.l(d, wh + PCI_L1PM_SUBSTAT_CTL1);
  pf!("\t\tL1SubCtl1: PCI-PM_L1.2%c PCI-PM_L1.1%c ASPM_L1.2%c ASPM_L1.1%c\n", flag(val, PCI_L1PM_SUBSTAT_CTL1_PM_L12), flag(val, PCI_L1PM_SUBSTAT_CTL1_PM_L11), flag(val, PCI_L1PM_SUBSTAT_CTL1_ASPM_L12), flag(val, PCI_L1PM_SUBSTAT_CTL1_ASPM_L11));

  if (l1_cap & PCI_L1PM_SUBSTAT_CAP_PM_L12) != 0 || (l1_cap & PCI_L1PM_SUBSTAT_CAP_ASPM_L12) != 0
    {
      pf!("\t\t\t   T_CommonMode=%dus", BITS(val, 8, 8));

      if (l1_cap & PCI_L1PM_SUBSTAT_CAP_ASPM_L12) != 0
	{
	  scale = BITS(val, 29, 3);
	  if scale > 5
	  {
	    pf!(" LTR1.2_Threshold=<error>");
	  }
	  else
	  {
	    pf!(" LTR1.2_Threshold=%lluns", BITS(val, 16, 10) as u64 * (self.cap_ltr_scale(scale) as u64));
	  }
	}
      pf!("\n");
    }

  val = self.l(d, wh + PCI_L1PM_SUBSTAT_CTL2);
  pf!("\t\tL1SubCtl2:");
  if (l1_cap & PCI_L1PM_SUBSTAT_CAP_PM_L12) != 0 || (l1_cap & PCI_L1PM_SUBSTAT_CAP_ASPM_L12) != 0
    {
      time = self.l1pm_calc_pwron(BITS(val, 0, 2), BITS(val, 3, 5));
      if time != !0
      {
	pf!(" T_PwrOn=%dus", time);
      }
      else
      {
	pf!(" T_PwrOn=<error>");
      }
    }
  pf!("\n");
}

    pub fn cap_ptm(&mut self, d: usize, mut wh: u32)
{
  let mut buff: u32 = 0;
  let mut clock: u32 = 0;

  pf!("Precision Time Measurement\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + 4, 8)
    {
      pf!("\t\t<unreadable>\n");
      return;
    }

  buff = self.l(d, wh + 4);
  pf!("\t\tPTMCap: ");
  pf!("Requester%c Responder%c Root%c\n", flag(buff, 0x1), flag(buff, 0x2), flag(buff, 0x4));

  clock = BITS(buff, 8, 8);
  pf!("\t\tPTMClockGranularity: ");
  match clock
    {
      0x00 => {
        pf!("Unimplemented\n");
      }
      0xff => {
        pf!("Greater than 254ns\n");
      }
      _ => {
        pf!("%huns\n", clock);
      }
    }

  buff = self.l(d, wh + 8);
  pf!("\t\tPTMControl: ");
  pf!("Enabled%c RootSelected%c\n", flag(buff, 0x1), flag(buff, 0x2));

  clock = BITS(buff, 8, 8);
  pf!("\t\tPTMEffectiveGranularity: ");
  match clock
    {
      0x00 => {
        pf!("Unknown\n");
      }
      0xff => {
        pf!("Greater than 254ns\n");
      }
      _ => {
        pf!("%huns\n", clock);
      }
    }
}

    pub fn print_rebar_range_size(&mut self, mut ld2_size: u32)
{

  if ld2_size >= 0 && ld2_size < 10
  {
    pf!(" %dMB", (1 << ld2_size));
  }
  else if ld2_size >= 10 && ld2_size < 20
  {
    pf!(" %dGB", (1 << (ld2_size-10)));
  }
  else if ld2_size >= 20 && ld2_size < 30
  {
    pf!(" %dTB", (1 << (ld2_size-20)));
  }
  else if ld2_size >= 30 && ld2_size < 40
  {
    pf!(" %dPB", (1 << (ld2_size-30)));
  }
  else if ld2_size >= 40 && ld2_size < 44
  {
    pf!(" %dEB", (1 << (ld2_size-40)));
  }
  else
  {
    pf!(" <unknown>");
  }
}

    pub fn cap_rebar(&mut self, d: usize, mut wh: u32, mut virt: u32)
{
  let mut sizes_buffer: u32 = 0; let mut control_buffer: u32 = 0; let mut ext_sizes: u32 = 0; let mut current_size: u32 = 0;
  let mut bar_index: u32 = 0; let mut barcount: u32 = 0; let mut i: u32 = 0;

  let mut num_bars: u32 = 1;

  pf!("%s Resizable BAR\n", if (virt) != 0 { "Virtual" } else { "Physical" });

  if self.verbose < 2
  {
    return;
  }

  for barcount in 0..num_bars
    {
      wh += 4;

      if !self.config_fetch(d, wh, 8)
        {
          pf!("\t\t<unreadable>\n");
          return;
        }

      sizes_buffer = self.l(d, wh) >> 4;
      wh += 4;
      control_buffer = self.l(d, wh);

      bar_index  = BITS(control_buffer, 0, 3);
      current_size = BITS(control_buffer, 8, 6);
      ext_sizes = BITS(control_buffer, 16, 16);

      if barcount == 0
        {

          num_bars = BITS(control_buffer, 5, 3);
	  if num_bars < 1 || num_bars > 6
	    {
	      pf!("\t\t<error in resizable BAR: num_bars=%d is out of specification>\n", num_bars);
	      break;
	    }
        }

      pf!("\t\tBAR %d: current size:", bar_index);
      self.print_rebar_range_size(current_size);

      if (sizes_buffer) != 0 || (ext_sizes) != 0
	{
	  pf!(", supported:");

	  for i in 0..28
	  {
	    if (sizes_buffer & (1 << i)) != 0
	    {
	      self.print_rebar_range_size(i);
	    }
	  }

	  for i in 0..16
	  {
	    if (ext_sizes & (1 << i)) != 0
	    {
	      self.print_rebar_range_size(i + 28);
	    }
	  }
	}

      pf!("\n");
    }
}

    pub fn cap_doe(&mut self, d: usize, mut wh: u32)
{
  let mut l: u32 = 0;

  pf!("Data Object Exchange\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_DOE_CAP, 0x14)
    {
      pf!("\t\t<unreadable>\n");
      return;
    }

  l = self.l(d, wh + PCI_DOE_CAP);
  pf!("\t\tDOECap: IntSup%c\n", flag(l, PCI_DOE_CAP_INT_SUPP));
  if (l & PCI_DOE_CAP_INT_SUPP) != 0
  {
    pf!("\t\t\tIntMsgNum %d\n", PCI_DOE_CAP_INT_MSG(l));
  }

  l = self.l(d, wh + PCI_DOE_CTL);
  pf!("\t\tDOECtl: IntEn%c\n", flag(l, PCI_DOE_CTL_INT));

  l = self.l(d, wh + PCI_DOE_STS);
  pf!("\t\tDOESta: Busy%c IntSta%c Error%c ObjectReady%c\n", flag(l, PCI_DOE_STS_BUSY), flag(l, PCI_DOE_STS_INT), flag(l, PCI_DOE_STS_ERROR), flag(l, PCI_DOE_STS_OBJECT_READY));
}

    pub fn offstr(&mut self, off: u32) -> String
{
    if self.verbose < 3
    {
        return String::new();
    }
    sf!("[%x]", off)
}

    pub fn ide_alg(&mut self, l: u32) -> String
{
    let algo: [&str; 1] = ["AES-GCM-256-96b"]; // AES-GCM 256 key size, 96b MAC
    if l == 0 { algo[l as usize].to_string() } else { "reserved".to_string() }
}

    pub fn cap_ide(&mut self, d: usize, mut wh: u32)
{
    let hdr_enc_mode: &[&str] = &["no", "17:2", "25:2", "33:2", "41:2"];
    let stream_state: &[&str] = &["insecure", "reserved", "secure"];
    let aggr: &[&str] = &["-", "=2", "=4", "=8"];
    let mut l: u32 = 0; let mut l2: u32 = 0; let mut linknum: u32 = 0; let mut selnum: u32 = 0; let mut addrnum: u32 = 0; let mut off: u32 = 0; let mut i: u32 = 0; let mut j: u32 = 0;

    pf!("Integrity & Data Encryption\n");

    if self.verbose < 2
    {
        return;
    }

    if !self.config_fetch(d, wh + PCI_IDE_CAP, 8)
      {
        pf!("\t\t<unreadable>\n");
        return;
      }

    l = self.l(d, wh + PCI_IDE_CAP);
    if (l & PCI_IDE_CAP_LINK_IDE_SUPP) != 0
    {
        linknum = PCI_IDE_CAP_LINK_TC_NUM(l) + 1;
    }
    if (l & PCI_IDE_CAP_SELECTIVE_IDE_SUPP) != 0
    {
        selnum = PCI_IDE_CAP_SELECTIVE_STREAMS_NUM(l) + 1;
    }

    pf!("\t\tIDECap: Lnk=%d Sel=%d FlowThru%c PartHdr%c Aggr%c PCPC%c IDE_KM%c Alg='%s' TCs=%d TeeLim%c\n", linknum, selnum, flag(l, PCI_IDE_CAP_FLOWTHROUGH_IDE_SUPP), flag(l, PCI_IDE_CAP_PARTIAL_HEADER_ENC_SUPP), flag(l, PCI_IDE_CAP_AGGREGATION_SUPP), flag(l, PCI_IDE_CAP_PCRC_SUPP), flag(l, PCI_IDE_CAP_IDE_KM_SUPP), &self.ide_alg(PCI_IDE_CAP_ALG(l)), PCI_IDE_CAP_LINK_TC_NUM(l) + 1, flag(l, PCI_IDE_CAP_TEE_LIMITED_SUPP) );

    l = self.l(d, wh + PCI_IDE_CTL);
    pf!("\t\tIDECtl: FTEn%c\n", flag(l, PCI_IDE_CTL_FLOWTHROUGH_IDE));

    off = wh + PCI_IDE_LINK_STREAM;

    if (linknum) != 0
      {
        if !self.config_fetch(d, off, 8 * linknum)
          {
            pf!("\t\t<unreadable>\n");
            return;
          }
        for i in 0..linknum
          {

            l = self.l(d, off);
            pf!("\t\t%sLinkIDE#%d Ctl: En%c NPR%s PR%s CPL%s PCRC%c HdrEnc=%s Alg='%s' TC%d ID%d\n", &self.offstr(off), i, flag(l, PCI_IDE_LINK_CTL_EN), aggr[(PCI_IDE_LINK_CTL_TX_AGGR_NPR(l)) as usize], aggr[(PCI_IDE_LINK_CTL_TX_AGGR_PR(l)) as usize], aggr[(PCI_IDE_LINK_CTL_TX_AGGR_CPL(l)) as usize], flag(l, PCI_IDE_LINK_CTL_EN), &TABLE(&hdr_enc_mode, PCI_IDE_LINK_CTL_PART_ENC(l)), &self.ide_alg(PCI_IDE_LINK_CTL_ALG(l)), PCI_IDE_LINK_CTL_TC(l), PCI_IDE_LINK_CTL_ID(l) );
            off += 4;

            
            l = self.l(d, off);
            pf!("\t\t%sLinkIDE#%d Sta: Status=%s RecvChkFail%c\n", &self.offstr(off), i, &TABLE(&stream_state, PCI_IDE_LINK_STS_STATUS(l)), flag(l, PCI_IDE_LINK_STS_RECVD_INTEGRITY_CHECK));
            off += 4;
          }
      }

    for i in 0..selnum
      {

        if !self.config_fetch(d, off, 20)
          {
            pf!("\t\t<unreadable>\n");
            return;
          }

        l = self.l(d, off);
        pf!("\t\t%sSelectiveIDE#%d Cap: RID#=%d\n", &self.offstr(off), i, PCI_IDE_SEL_CAP_BLOCKS_NUM(l));
        off += 4;
        addrnum = PCI_IDE_SEL_CAP_BLOCKS_NUM(l);

        l = self.l(d, off);

        pf!("\t\t%sSelectiveIDE#%d Ctl: En%c NPR%s PR%s CPL%s PCRC%c CFG%c HdrEnc=%s Alg='%s' TC%d ID%d%s\n", &self.offstr(off), i, flag(l, PCI_IDE_SEL_CTL_EN), aggr[(PCI_IDE_SEL_CTL_TX_AGGR_NPR(l)) as usize], aggr[(PCI_IDE_SEL_CTL_TX_AGGR_PR(l)) as usize], aggr[(PCI_IDE_SEL_CTL_TX_AGGR_CPL(l)) as usize], flag(l, PCI_IDE_SEL_CTL_PCRC_EN), flag(l, PCI_IDE_SEL_CTL_CFG_EN), &TABLE(&hdr_enc_mode, PCI_IDE_SEL_CTL_PART_ENC(l)), &self.ide_alg(PCI_IDE_SEL_CTL_ALG(l)), PCI_IDE_SEL_CTL_TC(l), PCI_IDE_SEL_CTL_ID(l), if (l & PCI_IDE_SEL_CTL_DEFAULT) != 0 { " Default" } else { "" } );
        off += 4;

        l = self.l(d, off);
        pf!("\t\t%sSelectiveIDE#%d Sta: %s RecvChkFail%c\n", &self.offstr(off), i , &TABLE(&stream_state, PCI_IDE_SEL_STS_STATUS(l)), flag(l, PCI_IDE_SEL_STS_RECVD_INTEGRITY_CHECK));
        off += 4;

        l = self.l(d, off);
        l2 = self.l(d, off + 4);

        pf!("\t\t%sSelectiveIDE#%d RID: Valid%c Base=%x Limit=%x SegBase=%x\n", &self.offstr(off), i, flag(l2, PCI_IDE_SEL_RID_2_VALID), PCI_IDE_SEL_RID_2_BASE(l2), PCI_IDE_SEL_RID_1_LIMIT(l), PCI_IDE_SEL_RID_2_SEG_BASE(l2));
        off += 8;

        if !self.config_fetch(d, off, addrnum * 12)
          {
            pf!("\t\t<unreadable>\n");
            return;
          }

        for j in 0..addrnum
          {
            let mut limit: u64 = 0; let mut base: u64 = 0;

            l = self.l(d, off);
            limit = self.l(d, off + 4) as u64;
            limit <<= 32;
            limit |= ((PCI_IDE_SEL_ADDR_1_LIMIT_LOW(l) << 20) | 0xFFFFF) as u64;
            base = self.l(d, off + 8) as u64;
            base <<= 32;
            base |= (PCI_IDE_SEL_ADDR_1_BASE_LOW(l) << 20) as u64;
            pf!("\t\t%sSelectiveIDE#%d RID#%d: Valid%c Base=%llx Limit=%llx\n", &self.offstr(off), i, j, flag(l, PCI_IDE_SEL_ADDR_1_VALID), base, limit);
            off += 12;
          }
      }
}

    pub fn l0p_exit_latency(&mut self, mut value: u32) -> &'static str
{
  let latencies: &[&str] = &["Less than 1us", "1us to less than 2us", "2us to less than 4us", "4us to less than 8us", "8us to less than 16us", "16us to less than 32us", "32us-64us", "More than 64us"];

  if value >= 0 && value <= 7
  {
    return latencies[(value) as usize];
  }
  return "Unknown";
}

    pub fn link_width_str(&mut self, width: u32) -> String
{
  match width
    {
      0 => "x1".into(),
      1 => "x2".into(),
      2 => "x4".into(),
      3 => "x8".into(),
      4 => "x16".into(),
      7 => "Dynamic".into(),
      _ => sf!("Unknown (%d)", width),
    }
}

    pub fn cap_dev3(&mut self, d: usize, mut wh: u32)
{
  let mut devcap3: u32 = 0;
  let mut devctl3: u32 = 0; let mut devsta3: u32 = 0;
  let mut buf = String::new();

  pf!("Device 3\n");

  if self.verbose < 2
  {
    return;
  }

  if !self.config_fetch(d, wh + PCI_DEV3_DEVCAP3, 4)
  {
    return;
  }
  devcap3 = self.l(d, wh + PCI_DEV3_DEVCAP3);

  pf!("\t\tDevCap3: DMWr Request Routing%c, 14-Bit Tag Completer%c, 14-Bit Tag Requester%c\n\t\t\t L0p%c", flag(devcap3, PCI_DEV3_DEVCAP3_DMWR_REQ), flag(devcap3, PCI_DEV3_DEVCAP3_14BIT_TAG_COMP), flag(devcap3, PCI_DEV3_DEVCAP3_14BIT_TAG_REQ), flag(devcap3, PCI_DEV3_DEVCAP3_L0P_SUPP));

  if (devcap3 & PCI_DEV3_DEVCAP3_L0P_SUPP) != 0
  {
    pf!(", Port L0p Exit Latency: %s, Retimer L0p Exit Latency: %s", self.l0p_exit_latency(PCI_DEV3_DEVCAP3_PORT_L0P_EXIT(devcap3)), self.l0p_exit_latency(PCI_DEV3_DEVCAP3_RETIMER_L0P_EXIT(devcap3)));
  }

  pf!("\n\t\t\t UIO Mem RdWr Completer%c, UIO Mem RdWr Requester%c\n", flag(devcap3, PCI_DEV3_DEVCAP3_UIO_MEM_RDWR_COMP), flag(devcap3, PCI_DEV3_DEVCAP3_UIO_MEM_RDWR_REQ));

  if !self.config_fetch(d, wh + PCI_DEV3_DEVCTL3, 2)
  {
    return;
  }
  devctl3 = self.w(d, wh + PCI_DEV3_DEVCTL3);

  pf!("\t\tDevCtl3: DMWr Requester%c, DMWr Egress Blocking%c, 14-Bit Tag Requester%c\n\t\t\t L0p%c, Target Link Width: %s\n\t\t\t UIO Mem RdWr Requester%c, UIO Request 256B Boundary%c\n", flag(devctl3, PCI_DEV3_DEVCTL3_DMWR_REQ_EN), flag(devctl3, PCI_DEV3_DEVCTL3_DMWR_EGRESS_BLK), flag(devctl3, PCI_DEV3_DEVCTL3_14BIT_TAG_REQ_EN), flag(devctl3, PCI_DEV3_DEVCTL3_L0P_EN), &self.link_width_str(PCI_DEV3_DEVCTL3_TARGET_LINK_WIDTH(devctl3)), flag(devctl3, PCI_DEV3_DEVCTL3_UIO_MEM_RDWR_REQ_EN), flag(!devctl3, PCI_DEV3_DEVCTL3_UIO_REQ_256B_DIS));

  if !self.config_fetch(d, wh + PCI_DEV3_DEVSTA3, 2)
  {
    return;
  }
  devsta3 = self.w(d, wh + PCI_DEV3_DEVSTA3);

  pf!("\t\tDevSta3: Initial Link Width: %s, Segment Captured%c, Remote L0p%c\n", &self.link_width_str(PCI_DEV3_DEVSTA3_INIT_LINK_WIDTH(devsta3)), flag(devsta3, PCI_DEV3_DEVSTA3_SEGMENT_CAPTURED), flag(devsta3, PCI_DEV3_DEVSTA3_REMOTE_L0P_SUPP));
}

    pub fn show_ext_caps(&mut self, d: usize, mut typ: u32)
{
  let mut wh: u32 = 0x100;
  let mut been_there = vec![0u8; 0x1000];
  loop
    {
      let mut header: u32 = 0;
      let mut id: u32 = 0; let mut version: u32 = 0;

      if !self.config_fetch(d, wh, 4)
      {
	break;
      }
      header = self.l(d, wh);
      if (header) == 0 || header == 0xffffffff
      {
	break;
      }
      id = header & 0xffff;
      version = (header >> 16) & 0xf;
      pf!("\tCapabilities: [%03x", wh);
      if self.verbose > 1
      {
	pf!(" v%d", version);
      }
      pf!("] ");
      been_there[wh as usize] = been_there[wh as usize].wrapping_add(1);
      if been_there[wh as usize] != 1
	{
	  pf!("<chain looped>\n");
	  break;
	}
      match id
	{
          PCI_EXT_CAP_ID_NULL => {
	    pf!("Null\n");
          }
          PCI_EXT_CAP_ID_AER => {
	    self.cap_aer(d, wh, typ);
          }
          PCI_EXT_CAP_ID_DPC => {
	    self.cap_dpc(d, wh);
          }
          PCI_EXT_CAP_ID_VC | PCI_EXT_CAP_ID_VC2 => {
	    self.cap_vc(d, wh);
          }
          PCI_EXT_CAP_ID_DSN => {
	    self.cap_dsn(d, wh);
          }
          PCI_EXT_CAP_ID_PB => {
	    pf!("Power Budgeting <?>\n");
          }
          PCI_EXT_CAP_ID_RCLINK => {
	    self.cap_rclink(d, wh);
          }
          PCI_EXT_CAP_ID_RCILINK => {
	    pf!("Root Complex Internal Link <?>\n");
          }
          PCI_EXT_CAP_ID_RCEC => {
	    self.cap_rcec(d, wh);
          }
          PCI_EXT_CAP_ID_MFVC => {
	    pf!("Multi-Function Virtual Channel <?>\n");
          }
          PCI_EXT_CAP_ID_RCRB => {
	    pf!("Root Complex Register Block <?>\n");
          }
          PCI_EXT_CAP_ID_VNDR => {
	    self.cap_evendor(d, wh);
          }
          PCI_EXT_CAP_ID_ACS => {
	    self.cap_acs(d, wh);
          }
          PCI_EXT_CAP_ID_ARI => {
	    self.cap_ari(d, wh);
          }
          PCI_EXT_CAP_ID_ATS => {
	    self.cap_ats(d, wh);
          }
          PCI_EXT_CAP_ID_SRIOV => {
	    self.cap_sriov(d, wh);
          }
          PCI_EXT_CAP_ID_MRIOV => {
	    pf!("Multi-Root I/O Virtualization <?>\n");
          }
          PCI_EXT_CAP_ID_MCAST => {
	    self.cap_multicast(d, wh, typ);
          }
          PCI_EXT_CAP_ID_PRI => {
	    self.cap_pri(d, wh);
          }
          PCI_EXT_CAP_ID_REBAR => {
	    self.cap_rebar(d, wh, 0);
          }
          PCI_EXT_CAP_ID_DPA => {
	    pf!("Dynamic Power Allocation <?>\n");
          }
          PCI_EXT_CAP_ID_TPH => {
	    self.cap_tph(d, wh);
          }
          PCI_EXT_CAP_ID_LTR => {
	    self.cap_ltr(d, wh);
          }
          PCI_EXT_CAP_ID_SECPCI => {
	    self.cap_sec(d, wh);
          }
          PCI_EXT_CAP_ID_PMUX => {
	    pf!("Protocol Multiplexing <?>\n");
          }
          PCI_EXT_CAP_ID_PASID => {
	    self.cap_pasid(d, wh);
          }
          PCI_EXT_CAP_ID_LNR => {
	    pf!("LN Requester <?>\n");
          }
          PCI_EXT_CAP_ID_L1PM => {
	    self.cap_l1pm(d, wh);
          }
          PCI_EXT_CAP_ID_PTM => {
	    self.cap_ptm(d, wh);
          }
          PCI_EXT_CAP_ID_M_PCIE => {
	    pf!("PCI Express over M_PHY <?>\n");
          }
          PCI_EXT_CAP_ID_FRS => {
	    pf!("FRS Queueing <?>\n");
          }
          PCI_EXT_CAP_ID_RTR => {
	    pf!("Readiness Time Reporting <?>\n");
          }
          PCI_EXT_CAP_ID_DVSEC => {
	    self.cap_dvsec(d, wh);
          }
          PCI_EXT_CAP_ID_VF_REBAR => {
	    self.cap_rebar(d, wh, 1);
          }
          PCI_EXT_CAP_ID_DLNK => {
	    pf!("Data Link Feature <?>\n");
          }
          PCI_EXT_CAP_ID_16GT => {
	    self.cap_phy_16gt(d, wh);
          }
          PCI_EXT_CAP_ID_LMR => {
	    self.cap_lmr(d, wh);
          }
          PCI_EXT_CAP_ID_HIER_ID => {
	    pf!("Hierarchy ID <?>\n");
          }
          PCI_EXT_CAP_ID_NPEM => {
	    pf!("Native PCIe Enclosure Management <?>\n");
          }
          PCI_EXT_CAP_ID_32GT => {
	    self.cap_phy_32gt(d, wh);
          }
          PCI_EXT_CAP_ID_DOE => {
	    self.cap_doe(d, wh);
          }
          PCI_EXT_CAP_ID_IDE => {
	    self.cap_ide(d, wh);
          }
          PCI_EXT_CAP_ID_64GT => {
	    self.cap_phy_64gt(d, wh);
          }
          PCI_EXT_CAP_ID_DEV3 => {
	    self.cap_dev3(d, wh);
          }
          _ => {
	    pf!("Extended Capability ID %#02x\n", id);
          }
	}
      wh = (header >> 20) & !3;
      if wh == 0 { break; }
    }
}

}

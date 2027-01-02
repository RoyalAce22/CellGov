//! A kept step of an SPU hides only what that step changed.

use super::*;
use crate::runtime::spu_channels::OutboundMailbox;

#[test]
fn a_kept_step_hides_only_the_mailbox_changes_of_that_step() {
    // Each row gives the number of inbound messages before the step, how many
    // of them the step reads, and whether the outbound mailboxes held their
    // message before the step. Then it gives whether the kept step hides an
    // empty inbound mailbox, and whether it hides the two outbound messages.
    let rows = [
        (0, 0, false, false, true),
        (0, 0, true, false, false),
        (1, 1, false, true, true),
        (2, 1, false, false, true),
    ];
    for (sent, read, held, emptied, hidden) in rows {
        let row = format!("sent {sent}, read {read}, held {held}");
        let mut rt = runtime_with_masked_stop();
        let spu = start_spu_that_writes(&mut rt, 20, Some(7));
        spawn(&mut rt, 1, vec![Step::Idle(1)], None, KERNEL_MSR, 0);
        let inbound = MailboxId::new(spu.raw());
        assert!(rt.mailbox_registry.register_at(inbound, 4));
        let mut mailbox = rt.mailbox_registry.get_mut(inbound).expect("the mailbox");
        for word in 0..sent {
            assert!(mailbox.try_send(word), "{row}");
        }
        drop(mailbox);
        // The window of SPU_Mbox_Stat gets the counts from before the step. The
        // SPU gives its message from its step on, so a window that already
        // counts the message gets the counts after the step.
        if !held {
            rt.project_spu_area(SPU);
        }
        assert_eq!(rt.step().expect("a step").unit, spu, "{row}");
        let mut mailbox = rt.mailbox_registry.get_mut(inbound).expect("the mailbox");
        for word in 0..read {
            assert_eq!(mailbox.try_receive(), Some(word), "{row}");
        }
        drop(mailbox);
        if held {
            rt.project_spu_area(SPU);
        }
        rt.time = GuestTicks::new(20);

        assert!(rt.keep_spu_step(spu), "{row}");

        let kept = &rt.held_inputs;
        assert_eq!(kept.hides_empty_mailbox(spu), emptied, "{row}");
        for mailbox in [OutboundMailbox::Message, OutboundMailbox::Interrupt] {
            assert_eq!(kept.hides_message_of(spu, mailbox), hidden, "{row}");
        }
    }
}

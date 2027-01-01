//! The channel of one GPU context that CellGov's hypervisor made, and what
//! each method does to it.
//!
//! The channel holds the state that no memory holds. The words `PUT`, `GET`
//! and `REF` are memory, so the channel does not hold them.
//!
//! The FIFO reads ahead of the methods that run. It puts each method in a
//! cache, and the channel runs them in order from there.
//!
//! A method has one of these results:
//! - It changes this state only.
//! - It gives a [`GpuMethodEffect`], which the walk lands.
//! - It changes nothing that CellGov holds, because it changes only the picture
//!   or it copies an empty image. CellGov draws no picture. See
//!   [`changes_only_the_picture`].
//! - It gives a [`GpuMethodRefusal`], which stops the run.

use std::collections::VecDeque;

use cellgov_diag::{Gap, System};
use cellgov_lv1::GpuSoftwareMethodError;
use cellgov_mem::lanes::{LaneValue, ObjectLanes};
use cellgov_ps3_abi::hw::rsx::{
    NV406E_SEMAPHORE_ACQUIRE, NV406E_SEMAPHORE_ALIGN, NV406E_SEMAPHORE_OFFSET,
    NV406E_SEMAPHORE_RELEASE, NV406E_SET_CONTEXT_DMA_SEMAPHORE, NV406E_SET_REFERENCE,
    NV4097_BACK_END_SEMAPHORE_ALIGN, NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE,
    NV4097_SET_SEMAPHORE_OFFSET,
};
use cellgov_ps3_abi::hw::rsx_method::{
    changes_only_the_picture, image_is_empty, memory_method, BIND_OBJECT, HANDLE_METHODS,
    METHOD_CACHE, NV3089_CLIP_SIZE, NV3089_IMAGE_IN, NV3089_IMAGE_OUT_SIZE,
    NV4097_SET_CONTEXT_DMA_SEMAPHORE, SUBCHANNELS,
};
use cellgov_ps3_abi::lv1::gpu::{
    gpu_flip_method, gpu_object_class, gpu_object_exists, gpu_semaphore_object, GpuObjectClass,
    GpuSemaphoreArea, GPU_SEMAPHORE_AREA_BYTES,
};
use cellgov_time::GuestTicks;

use super::method::{back_end_semaphore_value_swap, NvCommandKind, NvMethodHeader};

/// The methods below 0x100 that CellGov models. The channel runs them, and
/// no object does.
const CHANNEL_METHODS: [u16; 6] = [
    BIND_OBJECT,
    NV406E_SET_REFERENCE,
    NV406E_SET_CONTEXT_DMA_SEMAPHORE,
    NV406E_SEMAPHORE_OFFSET,
    NV406E_SEMAPHORE_ACQUIRE,
    NV406E_SEMAPHORE_RELEASE,
];

/// The state of one GPU channel that its commands change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GpuChannel {
    /// The offset at which the FIFO continues after the subroutine that it is
    /// in.
    pub subroutine: Option<u32>,
    /// The semaphore offsets of the channel class and of the 3D class, each
    /// `None` until a method sets it. A release or an acquire before that
    /// stops the run.
    ///
    /// Facts: `hw.rsx.semaphore_offset_registers`.
    offsets: [Option<u32>; 2],
    /// The handle of the semaphore object of the channel class.
    semaphores: Option<u32>,
    /// The handle that the 3D class selects for its semaphore object.
    engine_semaphores: Option<u32>,
    /// The command whose arguments the FIFO reads.
    open: Option<GpuOpenCommand>,
    /// The methods that the FIFO read and that did not run yet, oldest first.
    cache: VecDeque<GpuQueuedMethod>,
    /// The class of the object on each subchannel.
    bound: [Option<GpuObjectClass>; SUBCHANNELS],
    /// The clip size and the output size of the scaled image object, each
    /// `None` until a method sets it. A size that no method set does not make
    /// the image empty.
    image_sizes: [Option<u32>; 2],
    /// The guest time at which the oldest method got its turn, when it is a
    /// method that lv1 runs and lv1 did not run it yet.
    pub lv1_turn: Option<GuestTicks>,
}

/// A method command whose arguments are not all read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GpuOpenCommand {
    /// The offset of the header.
    command: u32,
    /// The method of the next argument, with its subchannel in bits 13 to 15.
    method: u16,
    /// The number of arguments that are left, at least 1.
    left: u16,
    /// Whether each argument goes to the next method.
    increment: bool,
}

/// A method that waits for its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuQueuedMethod {
    /// The offset of the header of its command.
    pub command: u32,
    /// The subchannel.
    pub subchannel: u8,
    /// The method.
    pub method: u16,
    /// The argument.
    pub argument: u32,
}

/// A semaphore: the memory of its object and its offset there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuSemaphore {
    /// The memory of the object.
    pub area: GpuSemaphoreArea,
    /// The offset in the memory.
    pub offset: u32,
}

/// What a method does outside the state of the channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuMethodEffect {
    /// Nothing.
    None,
    /// `REF` takes the value.
    Reference(u32),
    /// The channel waits until the semaphore holds the value.
    Acquire(GpuSemaphore, u32),
    /// The semaphore takes the value.
    Release(GpuSemaphore, u32),
    /// The method fails. The channel tries it again and runs no further
    /// method.
    Fails,
    /// lv1 runs the method. The channel runs the next one after it.
    RunByLv1,
}

/// A method whose effect CellGov does not know or does not model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GpuMethodRefusal {
    /// The handle names no object that CellGov knows, or, for a bind, no
    /// engine object.
    #[error("the handle {0:#010x} names no object that the method takes")]
    UnknownObject(u32),
    /// The subchannel has no object.
    #[error("the subchannel has no object")]
    NoObject,
    /// The class of the object gives the method no effect that CellGov
    /// models.
    #[error("the method of {}{}", class_name(*.0), touches(*.1))]
    Unmodelled(GpuObjectClass, Option<&'static str>),
    /// A method below 0x100 that CellGov does not model.
    #[error("the channel method")]
    UnmodelledChannelMethod,
    /// The method cannot use the semaphore object, for one of these reasons:
    /// - no method selected an object;
    /// - the handle names no semaphore object that CellGov knows;
    /// - for a release of the 3D class, the object has no write right.
    #[error("the semaphore object {0:x?} does not take the method")]
    SemaphoreObject(Option<u32>),
    /// No method set the semaphore offset.
    #[error("no method set the semaphore offset")]
    NoSemaphoreOffset,
    /// The semaphore offset is not aligned, or lies outside the object.
    #[error("the semaphore offset {0:#x} is not aligned or lies outside the object")]
    SemaphoreOffset(u32),
    /// lv1 runs the method, and its answer is a case that CellGov does not
    /// model.
    #[error(transparent)]
    Lv1(#[from] GpuSoftwareMethodError),
}

impl GpuMethodRefusal {
    /// The part of the GPU that CellGov does not model.
    pub const fn gap(&self) -> Gap {
        const METHOD: Gap = Gap::not_modelled(System::Gpu, "a GPU method");
        match self {
            Self::UnknownObject(_) => METHOD.when("its handle names no object that it takes"),
            Self::NoObject => METHOD.when("its subchannel has no object"),
            Self::Unmodelled(..) => METHOD,
            Self::UnmodelledChannelMethod => Gap::not_modelled(System::Gpu, "a channel method"),
            Self::SemaphoreObject(_) => METHOD.when("the semaphore object does not take it"),
            Self::NoSemaphoreOffset => METHOD.when("no method set the semaphore offset"),
            Self::SemaphoreOffset(_) => {
                METHOD.when("the semaphore offset is not aligned or lies outside the object")
            }
            Self::Lv1(error) => error.what,
        }
    }
}

fn class_name(class: GpuObjectClass) -> String {
    match class {
        GpuObjectClass::Lv1 => "lv1's own object".to_owned(),
        class => format!("class {:#x}", class.number()),
    }
}

fn touches(memory: Option<&str>) -> String {
    memory.map_or_else(String::new, |what| format!(", which writes {what}"))
}

impl GpuChannel {
    /// Drops the open command, the methods that did not run and
    /// [`Self::lv1_turn`], as a FIFO set-up of the context does. A method that
    /// waits or fails goes with them. The set-up writes no other value of this
    /// state.
    ///
    /// Facts: `lv1.gpu.channel_objects.setup_cache`,
    /// `lv1.gpu.channel_objects.setup_state`,
    /// `lv1.gpu.channel_objects.setup_saved_state`.
    pub fn restart(&mut self) {
        self.open = None;
        self.cache.clear();
        self.lv1_turn = None;
    }

    /// Whether the FIFO can read a word. The channel holds at most
    /// [`METHOD_CACHE`] methods that did not run.
    pub fn has_room(&self) -> bool {
        self.cache.len() < METHOD_CACHE
    }

    /// The offset of the command whose argument the FIFO reads next, or
    /// `None` when it reads a header next.
    pub fn open_command(&self) -> Option<u32> {
        self.open.map(|open| open.command)
    }

    /// Starts the method command at `command`. A header with no argument
    /// starts nothing.
    ///
    /// Bits 13 to 15 of `header.method` name the subchannel, and bits 2 to
    /// 12 name the method. The `hw/fifo/dma-pusher` chapter of envytools
    /// documents them.
    ///
    /// Returns `false` when an argument would go to a method past the last
    /// one of a subchannel.
    pub fn start_command(&mut self, command: u32, header: NvMethodHeader) -> bool {
        let increment = header.kind == NvCommandKind::Increment;
        let last = u32::from(header.count.saturating_sub(1)) * if increment { 4 } else { 0 };
        if u32::from(header.method & 0x1FFC) + last > 0x1FFC {
            return false;
        }
        self.open = (header.count > 0).then_some(GpuOpenCommand {
            command,
            method: header.method,
            left: header.count,
            increment,
        });
        true
    }

    /// Queues the method of the open command that takes `argument`. With no
    /// open command, it does nothing.
    ///
    /// # Errors
    ///
    /// Returns the method and keeps the state when it is a channel method
    /// that CellGov does not model. On the hardware, the FIFO refuses a method
    /// that no channel has before the method reaches the cache. The
    /// `hw/fifo/dma-pusher` chapter of envytools describes this check.
    pub fn queue(&mut self, argument: u32) -> Result<(), GpuQueuedMethod> {
        let Some(open) = self.open else {
            return Ok(());
        };
        let queued = GpuQueuedMethod {
            command: open.command,
            subchannel: (open.method >> 13) as u8,
            method: open.method & 0x1FFC,
            argument,
        };
        if queued.method < 0x0100 && !CHANNEL_METHODS.contains(&queued.method) {
            return Err(queued);
        }
        self.cache.push_back(queued);
        self.open = (open.left > 1).then(|| GpuOpenCommand {
            method: open.method.wrapping_add(if open.increment { 4 } else { 0 }),
            left: open.left - 1,
            ..open
        });
        Ok(())
    }

    /// The oldest method that did not run.
    pub fn oldest(&self) -> Option<GpuQueuedMethod> {
        self.cache.front().copied()
    }

    /// Drops the oldest method, which ran.
    pub fn drop_oldest(&mut self) {
        self.cache.pop_front();
    }

    /// Runs `method` with `argument` on `subchannel`.
    ///
    /// The channel class takes only its read-only semaphore objects. A select
    /// of a writable one fails and keeps the object before it. For the
    /// writable object of the labels, the captures show that no later method
    /// runs after the select. CellGov chose the same for device 8, because lv1
    /// makes the two writable objects with the same class.
    ///
    /// Facts: `topic:rsx_semaphore_channel_stop`,
    /// `lv1.gpu.fifo_interrupts.semaphore`.
    ///
    /// The `hw/fifo/puller` chapter of envytools describes the checks of the
    /// object and of the offset.
    ///
    /// # Errors
    ///
    /// Returns a [`GpuMethodRefusal`], and leaves the state as it was, when
    /// CellGov does not know what the method does.
    pub fn run_method(
        &mut self,
        subchannel: u8,
        method: u16,
        argument: u32,
    ) -> Result<GpuMethodEffect, GpuMethodRefusal> {
        let subchannel = usize::from(subchannel) % SUBCHANNELS;
        match method {
            BIND_OBJECT => {
                let class = gpu_object_class(argument);
                self.bound[subchannel] =
                    Some(class.ok_or(GpuMethodRefusal::UnknownObject(argument))?);
            }
            NV406E_SET_REFERENCE => return Ok(GpuMethodEffect::Reference(argument)),
            NV406E_SET_CONTEXT_DMA_SEMAPHORE => {
                let object = gpu_semaphore_object(argument)
                    .ok_or(GpuMethodRefusal::SemaphoreObject(Some(argument)))?;
                if object.writable {
                    return Ok(GpuMethodEffect::Fails);
                }
                self.semaphores = Some(argument);
            }
            NV406E_SEMAPHORE_OFFSET => {
                check_offset(argument, NV406E_SEMAPHORE_ALIGN)?;
                self.offsets[0] = Some(argument);
            }
            NV406E_SEMAPHORE_ACQUIRE => {
                return Ok(GpuMethodEffect::Acquire(
                    self.channel_semaphore()?,
                    argument,
                ))
            }
            NV406E_SEMAPHORE_RELEASE => {
                return Ok(GpuMethodEffect::Release(
                    self.channel_semaphore()?,
                    argument,
                ))
            }
            _ => return self.run_object_method(subchannel, method, argument),
        }
        Ok(GpuMethodEffect::None)
    }

    fn run_object_method(
        &mut self,
        subchannel: usize,
        method: u16,
        argument: u32,
    ) -> Result<GpuMethodEffect, GpuMethodRefusal> {
        use GpuObjectClass::{Lv1, ScaledImage, ThreeD};
        let class = self.bound[subchannel].ok_or(GpuMethodRefusal::NoObject)?;
        if HANDLE_METHODS.contains(&method) && !gpu_object_exists(argument) {
            return Err(GpuMethodRefusal::UnknownObject(argument));
        }
        // A copy of an empty image writes no byte.
        let empty = self.image_sizes.into_iter().flatten().any(image_is_empty);
        match (class, method) {
            (ThreeD, NV4097_SET_CONTEXT_DMA_SEMAPHORE) => {
                self.engine_semaphores = Some(argument);
            }
            (ThreeD, NV4097_SET_SEMAPHORE_OFFSET) => self.offsets[1] = Some(argument),
            (ThreeD, NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE) => {
                let semaphore = self.engine_semaphore()?;
                let value = back_end_semaphore_value_swap(argument);
                return Ok(GpuMethodEffect::Release(semaphore, value));
            }
            (ScaledImage, NV3089_CLIP_SIZE) => self.image_sizes[0] = Some(argument),
            (ScaledImage, NV3089_IMAGE_OUT_SIZE) => self.image_sizes[1] = Some(argument),
            (ScaledImage, NV3089_IMAGE_IN) if empty => {}
            (Lv1, _) if gpu_flip_method(method).is_some() => {
                return Ok(GpuMethodEffect::RunByLv1);
            }
            _ if changes_only_the_picture(class, method, argument) => {}
            _ => {
                return Err(GpuMethodRefusal::Unmodelled(
                    class,
                    memory_method(class, method),
                ))
            }
        }
        Ok(GpuMethodEffect::None)
    }

    /// The semaphore of the next acquire or release of the channel class.
    fn channel_semaphore(&self) -> Result<GpuSemaphore, GpuMethodRefusal> {
        semaphore(
            self.semaphores,
            false,
            self.offsets[0],
            NV406E_SEMAPHORE_ALIGN,
        )
    }

    /// The semaphore of the next release of the 3D class.
    fn engine_semaphore(&self) -> Result<GpuSemaphore, GpuMethodRefusal> {
        semaphore(
            self.engine_semaphores,
            true,
            self.offsets[1],
            NV4097_BACK_END_SEMAPHORE_ALIGN,
        )
    }
}

/// The semaphore at `offset` of the object `handle`, whose write right must
/// be `writable`.
fn semaphore(
    handle: Option<u32>,
    writable: bool,
    offset: Option<u32>,
    align: u32,
) -> Result<GpuSemaphore, GpuMethodRefusal> {
    let object = handle
        .and_then(gpu_semaphore_object)
        .filter(|object| object.writable == writable)
        .ok_or(GpuMethodRefusal::SemaphoreObject(handle))?;
    let offset = offset.ok_or(GpuMethodRefusal::NoSemaphoreOffset)?;
    check_offset(offset, align)?;
    Ok(GpuSemaphore {
        area: object.area,
        offset,
    })
}

/// Refuses a semaphore offset that is not a multiple of `align` or that lies
/// outside the object.
fn check_offset(offset: u32, align: u32) -> Result<(), GpuMethodRefusal> {
    if offset >= GPU_SEMAPHORE_AREA_BYTES || !offset.is_multiple_of(align) {
        return Err(GpuMethodRefusal::SemaphoreOffset(offset));
    }
    Ok(())
}

/// A present value of 32 bits as a lane, so 0 differs from an absent value.
fn present(value: Option<u32>) -> u64 {
    value.map_or(0, |value| 1 << 32 | u64::from(value))
}

/// The lane layout of the channel.
///
/// - Fields 1 and 2: the offset registers of the channel class and of the 3D
///   class.
/// - Fields 3 to 5: the subroutine and the two semaphore objects.
/// - Field 6: the open command. Slot 0 is its offset. Slot 1 is the next
///   method, with the arguments that are left from bit 16 and the increment
///   in bit 32.
/// - Field 7: the class on each subchannel, by slot.
/// - Field 8: the two sizes of the scaled image.
/// - Fields 9 and 10: the methods that did not run, by slot from the oldest.
///   Field 9 is the offset of the command. Field 10 is the argument, with the
///   method from bit 32 and the subchannel from bit 48.
/// - Field 11: the turn of a method that lv1 runs. Slot 0 is its presence and
///   slot 1 its time.
impl LaneValue for GpuChannel {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        let Self {
            subroutine,
            offsets,
            semaphores,
            engine_semaphores,
            open,
            cache,
            bound,
            image_sizes,
            lv1_turn,
        } = self;
        lanes.lane(1, 0, present(offsets[0]));
        lanes.lane(2, 0, present(offsets[1]));
        lanes.lane(3, 0, present(*subroutine));
        lanes.lane(4, 0, present(*semaphores));
        lanes.lane(5, 0, present(*engine_semaphores));
        if let Some(open) = open {
            let words = u64::from(open.left) << 16 | u64::from(open.method);
            lanes.lane(6, 0, present(Some(open.command)));
            lanes.lane(6, 1, u64::from(open.increment) << 32 | words);
        }
        for (slot, class) in (0..).zip(bound) {
            lanes.lane(7, slot, present(class.map(GpuObjectClass::number)));
        }
        for (slot, &size) in (0..).zip(image_sizes) {
            lanes.lane(8, slot, present(size));
        }
        for (slot, queued) in (0..).zip(cache) {
            let method = u64::from(queued.subchannel) << 16 | u64::from(queued.method);
            lanes.lane(9, slot, present(Some(queued.command)));
            lanes.lane(10, slot, method << 32 | u64::from(queued.argument));
        }
        if let Some(turn) = lv1_turn {
            lanes.lane(11, 0, 1);
            lanes.lane(11, 1, turn.raw());
        }
    }
}

#[cfg(test)]
#[path = "tests/channel_tests.rs"]
mod tests;

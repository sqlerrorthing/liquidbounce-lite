use std::ops::{Deref, DerefMut};
use pastey::paste as _paste;

pub trait EventData {
    type Owner: Event<Data = Self>;
}

pub trait Event: Deref<Target = Self::Data> + DerefMut {
    type Data: EventData<Owner = Self>;

    fn from_data(data: Self::Data) -> Self;

    fn into_data(self) -> Self::Data;
}

pub trait CancellableEvent: Event {
    fn is_cancelled(&self) -> bool;

    fn set_cancelled(&mut self);

    fn get_cancelled_mut(&mut self) -> &mut bool;
}

#[macro_export]
#[doc(hidden)]
macro_rules! _event {
    (
        $vis:vis struct $name:ident {
            data: {
                $(
                    $(#[$f_meta:meta])*
                    $f_vis:vis $f_name:ident : $f_type:ty
                ),*
            }
            extra: {
                $(
                    $f_e_vis:vis $f_e_name:ident : $f_e_type:ty = $e_default:expr
                ),*
            }
        }
    ) => {
        $crate::event::_paste! {
            $vis struct [<$name Data>] {
                $(
                    $(#[$f_meta])*
                    $f_vis $f_name : $f_type
                ),*
            }

            $vis struct $name {
                data: [<$name Data>],
                $(
                    $f_e_vis $f_e_name : $f_e_type
                ),*
            }

            impl $crate::EventData for [<$name Data>] {
                type Owner = $name;
            }

            impl $crate::Event for $name {
                type Data = [<$name Data>];

                fn from_data(data: Self::Data) -> Self {
                    Self {
                        data,
                        $(
                            $f_e_name: $e_default
                        )*
                    }
                }

                fn into_data(self) -> Self::Data {
                    self.data
                }
            }

            impl ::core::ops::Deref for $name {
                type Target = [<$name Data>];

                fn deref(&self) -> &Self::Target {
                    &self.data
                }
            }

            impl ::core::ops::DerefMut for $name {
                fn deref_mut(&mut self) -> &mut Self::Target {
                    &mut self.data
                }
            }
        }
    };
}

#[macro_export]
macro_rules! event {
    (
        $vis:vis struct $name:ident {
            $(
                $(#[$f_meta:meta])*
                $f_vis:vis $f_name:ident : $f_type:ty
            ),* $(,)?
        }
    ) => {
        $crate::_event! {
            $vis struct $name {
                data: {
                    $(
                        $(#[$f_meta])*
                        $f_vis $f_name : $f_type
                    ),*
                }
                extra: {}
            }
        }
    };
}

#[macro_export]
macro_rules! cancellable {
    (
        $vis:vis struct $name:ident {
            $(
                $(#[$f_meta:meta])*
                $f_vis:vis $f_name:ident : $f_type:ty
            ),* $(,)?
        }
    ) => {
        $crate::_event! {
            $vis struct $name {
                data: {
                    $(
                        $(#[$f_meta])*
                        $f_vis $f_name : $f_type
                    ),*
                }
                extra: {
                    cancelled: bool = false
                }
            }
        }

        impl $crate::CancellableEvent for $name {
            fn is_cancelled(&self) -> bool {
                self.cancelled
            }

            fn set_cancelled(&mut self) {
                self.cancelled = true;
            }

            fn get_cancelled_mut(&mut self) -> &mut bool {
                &mut self.cancelled
            }
        }
    };
}

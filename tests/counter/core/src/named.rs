//! Functions whose parameters are named like the functions and variables of
//! the adapters. The names are the test: every adapter has to compile them.

/// A number, passed and returned as an object.
#[hxn::interface]
pub struct Named {
    value: i32,
}

#[hxn::methods]
impl Named {
    pub fn new(value: i32) -> Self {
        Self { value }
    }

    pub fn value(&self) -> i32 {
        self.value
    }

    pub fn sum(&self, handle: &Named, manage: Option<&Named>) -> Named {
        Named::new(self.value + handle.value + manage.map_or(0, Named::value))
    }

    pub fn same(null_mut: i32, prim: i32) -> Option<Named> {
        (null_mut == prim).then(|| Named::new(prim))
    }

    pub fn listed(stream: i32, sender: i32) -> Vec<Named> {
        vec![Named::new(stream), Named::new(sender)]
    }

    pub fn reversed(bytes: &[u8]) -> Vec<u8> {
        bytes.iter().rev().copied().collect()
    }

    pub fn joined(string: &str, utf16: &str) -> String {
        format!("{string}{utf16}")
    }

    pub fn cut(data: &[u8], data_length: i32) -> Vec<u8> {
        let length = usize::try_from(data_length).unwrap_or(0);
        data[..length.min(data.len())].to_vec()
    }

    pub fn add_into(apart: &mut [u8], slice: &[u8], guard: i32) {
        for (to, from) in apart.iter_mut().zip(slice) {
            *to = to.wrapping_add(*from).wrapping_add(guard as u8);
        }
    }

    pub fn copy_into(elements_mut: &mut [f32], elements: &[f32]) {
        for (to, from) in elements_mut.iter_mut().zip(elements) {
            *to = *from;
        }
    }
}

use rusty_dnp3_api::{BinaryInputDataPointFlags, BinaryInputDataPointObject, RangeSpecifier, RustyDnp3Error};

use crate::application::common::{PointObjectDeserialiser, PointObjectSerialiser};

impl PointObjectSerialiser<BinaryInputDataPointObject> for BinaryInputDataPointObject {
    fn size(_object: &BinaryInputDataPointObject) -> Result<usize, RustyDnp3Error> {
        Ok(1)
    }

    fn serialise(object: &BinaryInputDataPointObject) -> Result<Vec<u8>, RustyDnp3Error> {
        let mut value = 0;
        value |= if object.state { 0x80 } else { 0x00 };
        value |= if object.chatter_filter { 0x20 } else { 0x00 };
        value |= if object.local_forced { 0x10 } else { 0x00 };
        value |= if object.remote_forced { 0x08 } else { 0x00 };
        value |= if object.comm_lost { 0x04 } else { 0x00 };
        value |= if object.restart { 0x02 } else { 0x00 };
        value |= if object.online { 0x01 } else { 0x00 };
        Ok(vec![value])
    }
}

impl PointObjectDeserialiser<BinaryInputDataPointObject> for BinaryInputDataPointObject {
    fn deserialise<'a>(data: &'a [u8]) -> Result<(BinaryInputDataPointObject, &'a [u8]), RustyDnp3Error> {
        if data.len() < 1 {
            return Err(RustyDnp3Error::DeserialisationError { reason: format!("No data while parsing binary input with flags") });
        }
        Ok((
            BinaryInputDataPointObject {
                state: data[0] & 0x80 != 0,
                chatter_filter: data[0] & 0x20 != 0,
                local_forced: data[0] & 0x10 != 0,
                remote_forced: data[0] & 0x08 != 0,
                comm_lost: data[0] & 0x04 != 0,
                restart: data[0] & 0x02 != 0,
                online: data[0] & 0x01 != 0,
            },
            &data[1..],
        ))
    }
}

pub fn calculate_object_size_binary_input_data_point_packed(
    remaining_bytes: usize,
    object: &BinaryInputDataPointFlags,
) -> Result<(usize, usize), RustyDnp3Error> {
    let header_size = (2 * object.start_index.octet_size() + 3) as usize; // 3 = Group + Variation + Qualifier

    let all_payload_bytes = object.flags.len() / 8 + if object.flags.len() % 8 != 0 { 1 } else { 0 };
    match (remaining_bytes, all_payload_bytes) {
        _ if remaining_bytes <= header_size => Ok((remaining_bytes, 0)),
        _ if remaining_bytes >= header_size + all_payload_bytes => Ok((remaining_bytes - (header_size + all_payload_bytes), object.flags.len())),
        _ => Ok((0, (8 * (remaining_bytes - header_size)))),
    }
}

pub fn serialise_binary_input_data_point_packed(object: &BinaryInputDataPointFlags) -> Result<Vec<u8>, RustyDnp3Error> {
    let prefix_code = object.start_index.range_qualifier_code();
    let stop_index = object.start_index.add(object.flags.len())?;
    let start_index_bytes: Vec<u8> = (&object.start_index).into();
    let stop_index_bytes: Vec<u8> = stop_index.into();

    let mut buffer = vec![0x01, 0x01];
    buffer.extend_from_slice(&prefix_code);
    buffer.extend_from_slice(&start_index_bytes);
    buffer.extend_from_slice(&stop_index_bytes);

    let mut flags_buffer = Vec::with_capacity(object.flags.len() / 8 + if object.flags.len() % 8 != 0 { 1 } else { 0 });
    for i in 0..object.flags.len() {
        let byte_index = i / 8;
        if byte_index >= flags_buffer.len() {
            flags_buffer.push(0);
        }
        if object.flags[i] {
            flags_buffer[byte_index] |= 1 << (i % 8)
        }
    }
    buffer.extend_from_slice(&flags_buffer);
    Ok(buffer)
}

pub fn deserialise_binary_input_data_point_packed<'a>(data: &'a [u8]) -> Result<(BinaryInputDataPointFlags, &'a [u8]), RustyDnp3Error> {
    if data.len() < 3 {
        return Err(RustyDnp3Error::DeserialisationError { reason: format!("not enough data while parsing binary input packed") });
    }
    // Ignore group and variation

    let (index_size, start_index, stop_index) = match data[2] {
        0x00 if data.len() < 5 => return Err(RustyDnp3Error::DeserialisationError { reason: format!("not enough data to decode Binary Input Packed") }),
        0x00 => (2, RangeSpecifier::OneOctet(data[3]), RangeSpecifier::OneOctet(data[4])),
        0x01 if data.len() < 7 => return Err(RustyDnp3Error::DeserialisationError { reason: format!("not enough data to decode Binary Input Packed") }),
        0x01 => (4, RangeSpecifier::TwoOctets(u16::from_le_bytes([data[3], data[4]])), RangeSpecifier::TwoOctets(u16::from_le_bytes([data[5], data[6]]))),
        0x02 if data.len() < 11 => return Err(RustyDnp3Error::DeserialisationError { reason: format!("not enough data to decode Binary Input Packed") }),
        0x02 => (8,
            RangeSpecifier::FourOctets(u32::from_le_bytes([data[3], data[4], data[5], data[6]])),
            RangeSpecifier::FourOctets(u32::from_le_bytes([data[7], data[8], data[9], data[10]])),
        ),
        x => return Err(RustyDnp3Error::DeserialisationError { reason: format!("unspported prefix code for Binary Input Packed: {x:#?}") }),
    };

    let start_index_value: usize = (&start_index).into();
    let stop_index_value: usize = (&stop_index).into();
    if start_index_value > stop_index_value {
        return Err(RustyDnp3Error::DeserialisationError { reason: format!("stop index must be greater than the start index") });
    }

    let number_of_objects = stop_index_value - start_index_value + 1;
    let required_bytes = (number_of_objects / 8) + (if number_of_objects % 8 != 0 { 1 } else { 0 });
    if data.len() < 3 + index_size + required_bytes {
        return Err(RustyDnp3Error::DeserialisationError { reason: format!("not enough data to deserialise Binary Input Packed objects") });
    }

    let mut flags_buffer = Vec::with_capacity(number_of_objects);
    for i in 0..number_of_objects {
        let byte_index = i / 8;
        if data[3 + index_size + byte_index] & (1 << (i % 8)) != 0 {
            flags_buffer.push(true);
        } else {
            flags_buffer.push(false);
        }
    }

    Ok((BinaryInputDataPointFlags {
        start_index,
        flags: flags_buffer,
    }, data))
}

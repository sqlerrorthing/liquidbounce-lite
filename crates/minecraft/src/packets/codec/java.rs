//! Types of Java and of libraries.

use std::marker::PhantomData;
use std::time::{Duration, SystemTime};

use client::packet::data::{BitSet, Either, GameProfile, ProfileProperty, PublicKey};
use client::{Quat, Vec3};
use patchit::jni::objects::{
    JCollection, JIterator, JMap, JObject, JObjectArray, JPrimitiveArray, JString,
};
use patchit::jni::refs::Reference;
use patchit::{Env, Error, Result};
use uuid::Uuid;

use super::{Codec, Constant, class, not_null};
use crate::java::{
    JavaArrayList, JavaBitSet, JavaCollection, JavaCounts, JavaEither, JavaEnumSet, JavaInstant,
    JavaIntArrayList, JavaIntList, JavaIntMap, JavaIterable, JavaKey, JavaLinkedHashMap,
    JavaLinkedHashMultimap, JavaLinkedHashSet, JavaMap, JavaMapEntry, JavaMultimap, JavaOptional,
    JavaOptionalInt, JavaPair, JavaProfile, JavaProperty, JavaPropertyMap, JavaUri, JavaUuid,
    Quaternionf, Quaternionfc, Vector3f, Vector3fc,
};
use crate::net::minecraft::util::Crypt;

/// Enough for the objects of most elements. More are fine, but the first ones are cheaper.
const OBJECTS: usize = 16;

/// Something that may be null.
#[derive(Debug)]
pub struct Nullable<C>(PhantomData<C>);

impl<C: Codec> Codec for Nullable<C> {
    type Rust = Option<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        match java.is_null() {
            true => Ok(None),
            false => C::read(env, java).map(Some),
        }
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        match value {
            Some(value) => C::write(env, value),
            None => Ok(JObject::null()),
        }
    }
}

/// Something that contains itself.
#[derive(Debug)]
pub struct InBox<C>(PhantomData<C>);

impl<C: Codec> Codec for InBox<C> {
    type Rust = Box<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        C::read(env, java).map(Box::new)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        C::write(env, value)
    }
}

/// An `Integer` and the like.
#[derive(Debug)]
pub struct Boxed<T>(PhantomData<T>);

macro_rules! boxed {
    ($($type:ident: $java:ident = $class:ident { $unbox:ident -> $jni:ident })*) => {$(
        patchit::java_class! {
            $java => java.lang.$class,
            methods {
                static fn value_of(value: $jni) -> $java,
                fn $unbox() -> $jni,
            },
        }

        impl Codec for Boxed<$type> {
            type Rust = $type;

            fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<$type> {
                Ok(env.cast_local::<$java>(not_null(java)?)?.$unbox(env)?)
            }

            fn write<'local>(env: &mut Env<'local>, value: &$type) -> Result<JObject<'local>> {
                Ok($java::value_of(env, *value)?.into())
            }
        }
    )*};
}

boxed! {
    bool: JavaBoolean = Boolean { boolean_value -> jboolean }
    i8: JavaByte = Byte { byte_value -> jbyte }
    i16: JavaShort = Short { short_value -> jshort }
    i32: JavaInteger = Integer { int_value -> jint }
    i64: JavaLong = Long { long_value -> jlong }
    f32: JavaFloat = Float { float_value -> jfloat }
    f64: JavaDouble = Double { double_value -> jdouble }
}

/// A `String`.
#[derive(Debug)]
pub struct Text;

impl Codec for Text {
    type Rust = String;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<String> {
        let java = env.cast_local::<JString>(not_null(java)?)?;
        Ok(java.try_to_string(env)?)
    }

    fn write<'local>(env: &mut Env<'local>, value: &String) -> Result<JObject<'local>> {
        Ok(env.new_string(value)?.into())
    }
}

/// A `URI`.
#[derive(Debug)]
pub struct Link;

impl Codec for Link {
    type Rust = String;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<String> {
        let java = env.cast_local::<JavaUri>(not_null(java)?)?;
        Ok(java.to_string(env)?.try_to_string(env)?)
    }

    fn write<'local>(env: &mut Env<'local>, value: &String) -> Result<JObject<'local>> {
        let uri = env.new_string(value)?;
        Ok(JavaUri::create(env, &uri)?.into())
    }
}

fn new_list<'local, C: Codec>(
    env: &mut Env<'local>,
    values: &[C::Rust],
) -> Result<JavaArrayList<'local>> {
    let list = JavaArrayList::new(env)?;
    for value in values {
        env.with_local_frame(OBJECTS, |env| {
            let element = C::write(env, value)?;
            list.add(env, &element)?;
            Ok::<_, Error>(())
        })?;
    }
    Ok(list)
}

/// A `List`, or anything else that has elements.
#[derive(Debug)]
pub struct ListOf<C>(PhantomData<C>);

impl<C: Codec> Codec for ListOf<C> {
    type Rust = Vec<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = not_null(java)?;
        if env.as_cast::<JavaCollection>(&java).is_ok() {
            let array = env.cast_local::<JavaCollection>(java)?.to_array(env)?;
            return read_elements::<C>(env, &array);
        }
        let iterator = env.cast_local::<JavaIterable>(java)?.iterator(env)?;
        let iterator = env.cast_local::<JIterator>(iterator)?;
        let mut values = Vec::new();
        while let Some(value) = env.with_local_frame(OBJECTS, |env| {
            let element = iterator.next(env)?;
            element.map(|element| C::read(env, element)).transpose()
        })? {
            values.push(value);
        }
        Ok(values)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        Ok(new_list::<C>(env, value)?.into())
    }
}

fn read_elements<C: Codec>(env: &mut Env, array: &JObjectArray) -> Result<Vec<C::Rust>> {
    let count = array.len(env)?;
    let mut values = Vec::with_capacity(count);
    for i in 0..count {
        values.push(env.with_local_frame(OBJECTS, |env| {
            let element = array.get_element(env, i)?;
            C::read(env, element)
        })?);
    }
    Ok(values)
}

/// A `Set` that keeps the order.
#[derive(Debug)]
pub struct SetOf<C>(PhantomData<C>);

impl<C: Codec> Codec for SetOf<C> {
    type Rust = Vec<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        ListOf::<C>::read(env, java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let list = new_list::<C>(env, value)?;
        let list = env.cast_local::<JCollection>(list)?;
        Ok(JavaLinkedHashSet::new(env, &list)?.into())
    }
}

/// An `EnumSet`.
#[derive(Debug)]
pub struct EnumSetOf<C>(PhantomData<C>);

impl<C: Codec<Rust = C> + Constant> Codec for EnumSetOf<C> {
    type Rust = Vec<C>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        ListOf::<C>::read(env, java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let class = class::<C::Java>(env)?;
        let set = JavaEnumSet::none_of(env, &class)?;
        let set = env.cast_local::<JavaCollection>(set)?;
        for constant in value {
            let constant = constant.java(env)?;
            set.add(env, &constant)?;
        }
        Ok(set.into())
    }
}

/// A `Map` that keeps the order.
#[derive(Debug)]
pub struct MapOf<K, V>(PhantomData<(K, V)>);

impl<K: Codec, V: Codec> Codec for MapOf<K, V> {
    type Rust = Vec<(K::Rust, V::Rust)>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let entries = env.cast_local::<JavaMap>(not_null(java)?)?.entry_set(env)?;
        ListOf::<MapEntry<K, V>>::read(env, entries.into())
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let map = JavaLinkedHashMap::new(env)?;
        let map = env.cast_local::<JavaMap>(map)?;
        for (key, value) in value {
            env.with_local_frame(OBJECTS, |env| {
                let (key, value) = (K::write(env, key)?, V::write(env, value)?);
                map.put(env, &key, &value)?;
                Ok::<_, Error>(())
            })?;
        }
        Ok(map.into())
    }
}

/// An entry of a map, which is only read.
struct MapEntry<K, V>(PhantomData<(K, V)>);

impl<K: Codec, V: Codec> Codec for MapEntry<K, V> {
    type Rust = (K::Rust, V::Rust);

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let entry = env.cast_local::<JavaMapEntry>(java)?;
        let (key, value) = (entry.get_key(env)?, entry.get_value(env)?);
        Ok((K::read(env, key)?, V::read(env, value)?))
    }

    fn write<'local>(_: &mut Env<'local>, _: &Self::Rust) -> Result<JObject<'local>> {
        Err(Error::msg("entries are written with their map"))
    }
}

/// An `Int2ObjectMap`.
#[derive(Debug)]
pub struct IntMapOf<C>(PhantomData<C>);

impl<C: Codec> Codec for IntMapOf<C> {
    type Rust = Vec<(i32, C::Rust)>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        MapOf::<Boxed<i32>, C>::read(env, java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let map = MapOf::<Boxed<i32>, C>::write(env, value)?;
        let map = env.cast_local::<JMap>(map)?;
        Ok(JavaIntMap::new(env, &map)?.into())
    }
}

/// An `Object2IntMap`.
#[derive(Debug)]
pub struct CountsOf<C>(PhantomData<C>);

impl<C: Codec> Codec for CountsOf<C> {
    type Rust = Vec<(C::Rust, i32)>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        MapOf::<C, Boxed<i32>>::read(env, java)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let map = MapOf::<C, Boxed<i32>>::write(env, value)?;
        let map = env.cast_local::<JMap>(map)?;
        Ok(JavaCounts::new(env, &map)?.into())
    }
}

#[derive(Debug)]
pub struct IntList;

impl Codec for IntList {
    type Rust = Vec<i32>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Vec<i32>> {
        let array = env.cast_local::<JavaIntList>(not_null(java)?)?;
        let array = array.to_int_array(env)?;
        Numbers::<i32>::read(env, array.into())
    }

    fn write<'local>(env: &mut Env<'local>, value: &Vec<i32>) -> Result<JObject<'local>> {
        let array = Numbers::<i32>::write(env, value)?;
        let array = env.cast_local::<JPrimitiveArray<i32>>(array)?;
        Ok(JavaIntArrayList::new(env, &array)?.into())
    }
}

/// An array of numbers.
#[derive(Debug)]
pub struct Numbers<T>(PhantomData<T>);

macro_rules! numbers {
    ($($type:ident)*) => {$(
        impl Codec for Numbers<$type> {
            type Rust = Vec<$type>;

            fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Vec<$type>> {
                let array = env.cast_local::<JPrimitiveArray<$type>>(not_null(java)?)?;
                let mut numbers = vec![$type::default(); array.len(env)?];
                array.get_region(env, 0, &mut numbers)?;
                Ok(numbers)
            }

            fn write<'local>(
                env: &mut Env<'local>,
                value: &Vec<$type>,
            ) -> Result<JObject<'local>> {
                let array = JPrimitiveArray::<$type>::new(env, value.len())?;
                array.set_region(env, 0, value)?;
                Ok(array.into())
            }
        }
    )*};
}

numbers! { i16 i32 i64 f32 f64 }

/// A `byte[]`.
#[derive(Debug)]
pub struct Bytes;

impl Codec for Bytes {
    type Rust = Vec<u8>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Vec<u8>> {
        let array = env.cast_local::<JPrimitiveArray<i8>>(not_null(java)?)?;
        Ok(env.convert_byte_array(&array)?)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Vec<u8>) -> Result<JObject<'local>> {
        Ok(env.byte_array_from_slice(value)?.into())
    }
}

/// An array of a class, `J` in the bindings.
#[derive(Debug)]
pub struct ArrayOf<C, J>(PhantomData<(C, J)>);

impl<C: Codec, J: Reference> Codec for ArrayOf<C, J> {
    type Rust = Vec<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let array = env.cast_local::<JObjectArray>(not_null(java)?)?;
        read_elements::<C>(env, &array)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let class = class::<J>(env)?;
        let array = env.new_object_array(value.len() as i32, &class, JObject::null())?;
        for (i, value) in value.iter().enumerate() {
            env.with_local_frame(OBJECTS, |env| {
                let element = C::write(env, value)?;
                array.set_element(env, i, &element)?;
                Ok::<_, Error>(())
            })?;
        }
        Ok(array.into())
    }
}

#[derive(Debug)]
pub struct OptionalOf<C>(PhantomData<C>);

impl<C: Codec> Codec for OptionalOf<C> {
    type Rust = Option<C::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = env.cast_local::<JavaOptional>(not_null(java)?)?;
        let value = java.or_else(env, JObject::null())?;
        Nullable::<C>::read(env, value)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let value = Nullable::<C>::write(env, value)?;
        Ok(JavaOptional::of_nullable(env, &value)?.into())
    }
}

#[derive(Debug)]
pub struct OptionalInt;

impl Codec for OptionalInt {
    type Rust = Option<i32>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Option<i32>> {
        let java = env.cast_local::<JavaOptionalInt>(not_null(java)?)?;
        Ok(match java.is_present(env)? {
            true => Some(java.get_as_int(env)?),
            false => None,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &Option<i32>) -> Result<JObject<'local>> {
        Ok(match value {
            Some(value) => JavaOptionalInt::of(env, *value)?,
            None => JavaOptionalInt::empty(env)?,
        }
        .into())
    }
}

/// A `BitSet`.
#[derive(Debug)]
pub struct Bits;

impl Codec for Bits {
    type Rust = BitSet;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<BitSet> {
        let groups = env.cast_local::<JavaBitSet>(not_null(java)?)?;
        let groups = groups.to_long_array(env)?;
        let groups = Numbers::<i64>::read(env, groups.into())?;
        Ok(BitSet(groups.into_iter().map(i64::cast_unsigned).collect()))
    }

    fn write<'local>(env: &mut Env<'local>, value: &BitSet) -> Result<JObject<'local>> {
        let groups = value.0.iter().map(|group| group.cast_signed()).collect();
        let groups = Numbers::<i64>::write(env, &groups)?;
        let groups = env.cast_local::<JPrimitiveArray<i64>>(groups)?;
        Ok(JavaBitSet::value_of(env, &groups)?.into())
    }
}

/// A `UUID`.
#[derive(Debug)]
pub struct UniqueId;

impl Codec for UniqueId {
    type Rust = Uuid;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Uuid> {
        let java = env.cast_local::<JavaUuid>(not_null(java)?)?;
        let high = java.get_most_significant_bits(env)?;
        let low = java.get_least_significant_bits(env)?;
        Ok(Uuid::from_u64_pair(
            high.cast_unsigned(),
            low.cast_unsigned(),
        ))
    }

    fn write<'local>(env: &mut Env<'local>, value: &Uuid) -> Result<JObject<'local>> {
        let (high, low) = value.as_u64_pair();
        Ok(JavaUuid::new(env, high.cast_signed(), low.cast_signed())?.into())
    }
}

/// An `Instant`.
#[derive(Debug)]
pub struct Moment;

impl Codec for Moment {
    type Rust = SystemTime;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<SystemTime> {
        let java = env.cast_local::<JavaInstant>(not_null(java)?)?;
        let (seconds, nanoseconds) = (java.get_epoch_second(env)?, java.get_nano(env)?);
        let whole = Duration::from_secs(seconds.unsigned_abs());
        let time = match seconds {
            0.. => SystemTime::UNIX_EPOCH.checked_add(whole),
            _ => SystemTime::UNIX_EPOCH.checked_sub(whole),
        };
        time.map(|time| time + Duration::from_nanos(u64::from(nanoseconds.unsigned_abs())))
            .ok_or_else(|| Error::msg("the time is too far away"))
    }

    fn write<'local>(env: &mut Env<'local>, value: &SystemTime) -> Result<JObject<'local>> {
        let (seconds, nanoseconds) = match value.duration_since(SystemTime::UNIX_EPOCH) {
            Ok(after) => (after.as_secs() as i64, i64::from(after.subsec_nanos())),
            Err(before) => {
                let before = before.duration();
                (
                    -(before.as_secs() as i64),
                    -i64::from(before.subsec_nanos()),
                )
            }
        };
        Ok(JavaInstant::of_epoch_second(env, seconds, nanoseconds)?.into())
    }
}

/// A `PublicKey`.
#[derive(Debug)]
pub struct EncodedKey;

impl Codec for EncodedKey {
    type Rust = PublicKey;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<PublicKey> {
        let bytes = env
            .cast_local::<JavaKey>(not_null(java)?)?
            .get_encoded(env)?;
        Ok(PublicKey(env.convert_byte_array(&bytes)?))
    }

    fn write<'local>(env: &mut Env<'local>, value: &PublicKey) -> Result<JObject<'local>> {
        let bytes = env.byte_array_from_slice(&value.0)?;
        Ok(Crypt::byte_to_public_key(env, &bytes)?)
    }
}

#[derive(Debug)]
pub struct EitherOf<L, R>(PhantomData<(L, R)>);

impl<L: Codec, R: Codec> Codec for EitherOf<L, R> {
    type Rust = Either<L::Rust, R::Rust>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = env.cast_local::<JavaEither>(not_null(java)?)?;
        let left = java.left(env)?.or_else(env, JObject::null())?;
        if !left.is_null() {
            return L::read(env, left).map(Either::Left);
        }
        let right = java.right(env)?.or_else(env, JObject::null())?;
        R::read(env, right).map(Either::Right)
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        Ok(match value {
            Either::Left(left) => {
                let left = L::write(env, left)?;
                JavaEither::left_of(env, &left)?
            }
            Either::Right(right) => {
                let right = R::write(env, right)?;
                JavaEither::right_of(env, &right)?
            }
        }
        .into())
    }
}

#[derive(Debug)]
pub struct PairOf<A, B>(PhantomData<(A, B)>);

impl<A: Codec, B: Codec> Codec for PairOf<A, B> {
    type Rust = (A::Rust, B::Rust);

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let java = env.cast_local::<JavaPair>(not_null(java)?)?;
        let (first, second) = (java.get_first(env)?, java.get_second(env)?);
        Ok((A::read(env, first)?, B::read(env, second)?))
    }

    fn write<'local>(env: &mut Env<'local>, (a, b): &Self::Rust) -> Result<JObject<'local>> {
        let (first, second) = (A::write(env, a)?, B::write(env, b)?);
        Ok(JavaPair::new(env, &first, &second)?.into())
    }
}

/// A `GameProfile`.
#[derive(Debug)]
pub struct Profile;

impl Codec for Profile {
    type Rust = GameProfile;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<GameProfile> {
        let java = env.cast_local::<JavaProfile>(not_null(java)?)?;
        let (id, name, properties) = (java.id(env)?, java.name(env)?, java.properties(env)?);
        Ok(GameProfile {
            id: UniqueId::read(env, id.into())?,
            name: Text::read(env, name.into())?,
            properties: ProfileProperties::read(env, properties.into())?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &GameProfile) -> Result<JObject<'local>> {
        let id = UniqueId::write(env, &value.id)?;
        let id = env.cast_local::<JavaUuid>(id)?;
        let properties = ProfileProperties::write(env, &value.properties)?;
        let properties = env.cast_local::<JavaPropertyMap>(properties)?;
        let name = env.new_string(&value.name)?;
        Ok(JavaProfile::new(env, &id, &name, &properties)?.into())
    }
}

/// A `PropertyMap`.
#[derive(Debug)]
pub struct ProfileProperties;

impl Codec for ProfileProperties {
    type Rust = Vec<ProfileProperty>;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Self::Rust> {
        let properties = env
            .cast_local::<JavaMultimap>(not_null(java)?)?
            .values(env)?;
        ListOf::<Property>::read(env, properties.into())
    }

    fn write<'local>(env: &mut Env<'local>, value: &Self::Rust) -> Result<JObject<'local>> {
        let map = JavaLinkedHashMultimap::create(env)?;
        let map = env.cast_local::<JavaMultimap>(map)?;
        for property in value {
            let name = env.new_string(&property.name)?;
            let property = Property::write(env, property)?;
            map.put(env, &name, &property)?;
        }
        Ok(JavaPropertyMap::new(env, &map)?.into())
    }
}

struct Property;

impl Codec for Property {
    type Rust = ProfileProperty;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<ProfileProperty> {
        let java = env.cast_local::<JavaProperty>(not_null(java)?)?;
        let (name, value) = (java.name(env)?, java.value(env)?);
        let signature = java.signature(env)?;
        Ok(ProfileProperty {
            name: Text::read(env, name.into())?,
            value: Text::read(env, value.into())?,
            signature: Nullable::<Text>::read(env, signature.into())?,
        })
    }

    fn write<'local>(env: &mut Env<'local>, value: &ProfileProperty) -> Result<JObject<'local>> {
        let name = env.new_string(&value.name)?;
        let signature = Nullable::<Text>::write(env, &value.signature)?;
        let signature = env.cast_local::<JString>(signature)?;
        let value = env.new_string(&value.value)?;
        Ok(JavaProperty::new(env, &name, &value, &signature)?.into())
    }
}

#[derive(Debug)]
pub struct Vector;

impl Codec for Vector {
    type Rust = Vec3;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Vec3> {
        let java = env.cast_local::<Vector3fc>(not_null(java)?)?;
        Ok(Vec3::new(java.x(env)?, java.y(env)?, java.z(env)?))
    }

    fn write<'local>(env: &mut Env<'local>, value: &Vec3) -> Result<JObject<'local>> {
        Ok(Vector3f::new(env, value.x, value.y, value.z)?.into())
    }
}

#[derive(Debug)]
pub struct Quaternion;

impl Codec for Quaternion {
    type Rust = Quat;

    fn read<'local>(env: &mut Env<'local>, java: JObject<'local>) -> Result<Quat> {
        let java = env.cast_local::<Quaternionfc>(not_null(java)?)?;
        let (x, y, z, w) = (java.x(env)?, java.y(env)?, java.z(env)?, java.w(env)?);
        Ok(Quat::from_xyzw(x, y, z, w))
    }

    fn write<'local>(env: &mut Env<'local>, value: &Quat) -> Result<JObject<'local>> {
        Ok(Quaternionf::new(env, value.x, value.y, value.z, value.w)?.into())
    }
}

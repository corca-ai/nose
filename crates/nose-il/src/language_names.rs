//! Names that a language gives to every file.
use crate::Lang;
use rustc_hash::FxHashSet;
use std::sync::LazyLock;

const JAVA: &str =
    " AbstractMethodError Appendable ArithmeticException ArrayIndexOutOfBoundsException \
    ArrayStoreException AssertionError AutoCloseable Boolean Byte CharSequence Character Class \
    ClassCastException ClassLoader ClassNotFoundException CloneNotSupportedException Cloneable \
    Comparable Double Enum Error Exception ExceptionInInitializerError Float FunctionalInterface \
    IllegalAccessException IllegalArgumentException IllegalMonitorStateException \
    IllegalStateException IndexOutOfBoundsException InheritableThreadLocal InstantiationException \
    Integer InterruptedException Iterable LinkageError Long Math NegativeArraySizeException \
    NoClassDefFoundError NoSuchFieldError NoSuchFieldException NoSuchMethodError \
    NoSuchMethodException NullPointerException Number NumberFormatException Object \
    OutOfMemoryError Process ProcessBuilder Runnable Runtime RuntimeException SecurityException \
    Short StackOverflowError StackTraceElement StrictMath String StringBuffer StringBuilder \
    StringIndexOutOfBoundsException System Thread ThreadGroup ThreadLocal Throwable \
    UnsupportedOperationException VerifyError Void ";

const RUST: &str =
    " Some None Ok Err Box String Vec Option Result Default Clone Drop From Into Iterator \
    ToString TryFrom TryInto AsRef AsMut Extend IntoIterator bool char str f32 f64 i8 i16 i32 i64 \
    i128 isize u8 u16 u32 u64 u128 usize assert assert_eq assert_ne concat dbg debug_assert \
    debug_assert_eq debug_assert_ne drop eprint eprintln format format_args matches panic print \
    println stringify todo unimplemented unreachable vec write writeln ";

/// Without the functions that a type can have too, such as `min`: there a member hides them.
const SWIFT: &str =
    " Array Bool Character ClosedRange CollectionOfOne Dictionary Double Float Int Int16 Int32 \
    Int64 Int8 ObjectIdentifier Optional Range Result Set String Substring UInt UInt16 UInt32 \
    UInt64 UInt8 UnsafeBufferPointer UnsafeMutableBufferPointer UnsafeMutablePointer \
    UnsafeMutableRawBufferPointer UnsafeMutableRawPointer UnsafePointer UnsafeRawBufferPointer \
    UnsafeRawPointer Void assert assertionFailure fatalError precondition preconditionFailure ";

/// The standard library, as far as no setting changes it, such as `NDEBUG` does with `assert`.
const C: &str =
    " EOF NULL abort abs acos asin atan atan2 atof atoi atol atoll bsearch calloc ceil clearerr \
    clock cos cosh difftime div exit exp fabs fclose feof ferror fflush fgetc fgets floor fmod \
    fopen fprintf fputc fputs fread free freopen frexp fscanf fseek ftell fwrite getc getchar \
    getenv gmtime isalnum isalpha iscntrl isdigit isgraph islower isprint ispunct isspace isupper \
    isxdigit labs ldexp localtime log log10 longjmp malloc memchr memcmp memcpy memmove memset \
    mktime modf perror pow printf putc putchar puts qsort raise rand realloc remove rename rewind \
    scanf setbuf setvbuf signal sin sinh size_t snprintf sprintf sqrt srand sscanf stderr stdin \
    stdout strcat strchr strcmp strcoll strcpy strcspn strerror strftime strlen strncat strncmp \
    strncpy strpbrk strrchr strspn strstr strtod strtok strtol strtoll strtoul strtoull strxfrm \
    system tan tanh time tmpfile tolower toupper ungetc vfprintf vprintf vsnprintf vsprintf ";

const GO: &str =
    " append bool byte cap clear close complex complex128 complex64 copy delete error false \
    float32 float64 imag int int16 int32 int64 int8 iota len make max min new nil panic print \
    println real recover rune string true uint uint16 uint32 uint64 uint8 uintptr ";

/// Whether `name` means the same in every file that does not define it.
pub fn is_language_name(lang: Lang, name: &str) -> bool {
    type Names = LazyLock<FxHashSet<&'static str>>;
    static OF_JAVA: Names = LazyLock::new(|| JAVA.split_whitespace().collect());
    static OF_RUST: Names = LazyLock::new(|| RUST.split_whitespace().collect());
    static OF_SWIFT: Names = LazyLock::new(|| SWIFT.split_whitespace().collect());
    static OF_GO: Names = LazyLock::new(|| GO.split_whitespace().collect());
    static OF_C: Names = LazyLock::new(|| C.split_whitespace().collect());
    let names = match lang {
        Lang::Java => &OF_JAVA,
        Lang::Rust => &OF_RUST,
        Lang::Swift => &OF_SWIFT,
        Lang::Go => &OF_GO,
        Lang::C => &OF_C,
        _ => return false,
    };
    names.contains(name)
}

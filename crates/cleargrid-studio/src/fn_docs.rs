#![forbid(unsafe_code)]

use crate::dto::FnEntryDto;

#[allow(dead_code)]
#[path = "../../cleargrid-desktop/src/fn_catalog.rs"]
pub mod fn_catalog;

pub fn fn_doc(name: &str, category: &str) -> (&'static str, &'static str) {
    match name {
        "SUM" => ("SUM(number1, [number2], ...)", "Adds all numbers in a range of cells."),
        "SUMIF" => ("SUMIF(range, criteria, [sum_range])", "Sums the cells specified by a given condition."),
        "SUMIFS" => ("SUMIFS(sum_range, criteria_range1, criteria1, ...)", "Adds cells specified by a given set of conditions."),
        "SUMPRODUCT" => ("SUMPRODUCT(array1, [array2], ...)", "Returns the sum of products of corresponding array components."),
        "AVERAGE" => ("AVERAGE(number1, [number2], ...)", "Returns the arithmetic mean of its arguments."),
        "AVERAGEIF" => ("AVERAGEIF(range, criteria, [average_range])", "Returns the average of cells meeting a criterion."),
        "AVERAGEIFS" => ("AVERAGEIFS(avg_range, criteria_range1, criteria1, ...)", "Returns the average of cells meeting multiple criteria."),
        "COUNT" => ("COUNT(value1, [value2], ...)", "Counts how many cells contain numbers."),
        "COUNTA" => ("COUNTA(value1, [value2], ...)", "Counts how many cells are not empty."),
        "COUNTIF" => ("COUNTIF(range, criteria)", "Counts cells within a range that meet a criterion."),
        "COUNTIFS" => ("COUNTIFS(criteria_range1, criteria1, ...)", "Counts cells matching multiple criteria."),
        "MIN" => ("MIN(number1, [number2], ...)", "Returns the smallest numeric value in a range."),
        "MAX" => ("MAX(number1, [number2], ...)", "Returns the largest numeric value in a range."),
        "MEDIAN" => ("MEDIAN(number1, [number2], ...)", "Returns the median of the given numbers."),
        "STDEV.S" => ("STDEV.S(number1, [number2], ...)", "Estimates sample standard deviation."),
        "VAR.S" => ("VAR.S(number1, [number2], ...)", "Estimates sample variance."),
        "ROUND" => ("ROUND(number, num_digits)", "Rounds a number to a specified number of digits."),
        "ABS" => ("ABS(number)", "Returns the absolute value of a number."),
        "SQRT" => ("SQRT(number)", "Returns a positive square root."),
        "POWER" => ("POWER(number, power)", "Returns the result of a number raised to a power."),
        "IF" => ("IF(logical_test, value_if_true, [value_if_false])", "Checks whether a condition is met and returns one value if TRUE or another if FALSE."),
        "IFS" => ("IFS(test1, value1, [test2, value2], ...)", "Checks one or more conditions and returns the first TRUE result."),
        "IFERROR" => ("IFERROR(value, value_if_error)", "Returns a fallback value if a formula evaluates to an error."),
        "IFNA" => ("IFNA(value, value_if_na)", "Returns a fallback value if the expression resolves to #N/A."),
        "AND" => ("AND(logical1, [logical2], ...)", "Returns TRUE if all arguments are TRUE."),
        "OR" => ("OR(logical1, [logical2], ...)", "Returns TRUE if any argument is TRUE."),
        "NOT" => ("NOT(logical)", "Reverses the logic of its argument."),
        "XLOOKUP" => ("XLOOKUP(lookup_value, lookup_array, return_array, [if_not_found])", "Searches a range or array and returns the item corresponding to the first match."),
        "VLOOKUP" => ("VLOOKUP(lookup_value, table_array, col_index_num, [range_lookup])", "Looks up a value in the leftmost column of a table and returns a value in the same row."),
        "HLOOKUP" => ("HLOOKUP(lookup_value, table_array, row_index_num, [range_lookup])", "Looks up a value in the top row of a table and returns a value in the same column."),
        "INDEX" => ("INDEX(array, row_num, [column_num])", "Returns the value at a given row and column intersection."),
        "MATCH" => ("MATCH(lookup_value, lookup_array, [match_type])", "Searches for an item in a range and returns its relative position."),
        "OFFSET" => ("OFFSET(reference, rows, cols, [height], [width])", "Returns a reference offset from a given reference (volatile)."),
        "INDIRECT" => ("INDIRECT(ref_text, [a1])", "Returns the reference specified by a text string (volatile)."),
        "FILTER" => ("FILTER(array, include, [if_empty])", "Filters a range of data based on criteria you define."),
        "SORT" => ("SORT(array, [sort_index], [sort_order], [by_col])", "Sorts the contents of a range or array."),
        "UNIQUE" => ("UNIQUE(array, [by_col], [exactly_once])", "Returns a list of unique values in a list or range."),
        "NPV" => ("NPV(rate, value1, [value2], ...)", "Calculates the net present value of an investment."),
        "XNPV" => ("XNPV(rate, values, dates)", "Returns the net present value for a schedule of cash flows."),
        "IRR" => ("IRR(values, [guess])", "Returns the internal rate of return for a series of cash flows."),
        "XIRR" => ("XIRR(values, dates, [guess])", "Returns the internal rate of return for a schedule of cash flows."),
        "PMT" => ("PMT(rate, nper, pv, [fv], [type])", "Calculates the payment for a loan based on constant payments and interest rate."),
        "PV" => ("PV(rate, nper, pmt, [fv], [type])", "Returns the present value of an investment."),
        "FV" => ("FV(rate, nper, pmt, [pv], [type])", "Returns the future value of an investment."),
        "RATE" => ("RATE(nper, pmt, pv, [fv], [type], [guess])", "Returns the interest rate per period of an annuity."),
        "CONCAT" => ("CONCAT(text1, [text2], ...)", "Combines the text from multiple ranges and/or strings."),
        "TEXTJOIN" => ("TEXTJOIN(delimiter, ignore_empty, text1, ...)", "Joins text from multiple ranges using a delimiter."),
        "TEXT" => ("TEXT(value, format_text)", "Formats a number and converts it to text."),
        "LEFT" => ("LEFT(text, [num_chars])", "Returns the specified number of characters from the start of a text string."),
        "RIGHT" => ("RIGHT(text, [num_chars])", "Returns the specified number of characters from the end of a text string."),
        "MID" => ("MID(text, start_num, num_chars)", "Returns characters from the middle of a text string."),
        "LEN" => ("LEN(text)", "Returns the number of characters in a text string."),
        "TRIM" => ("TRIM(text)", "Removes extra spaces from text."),
        "UPPER" => ("UPPER(text)", "Converts text to uppercase."),
        "LOWER" => ("LOWER(text)", "Converts text to lowercase."),
        "TODAY" => ("TODAY()", "Returns the serial number of today's date (volatile)."),
        "NOW" => ("NOW()", "Returns the serial number of the current date and time (volatile)."),
        "DATE" => ("DATE(year, month, day)", "Returns the serial number of a particular date."),
        "YEAR" => ("YEAR(serial_number)", "Converts a serial number to a year."),
        "MONTH" => ("MONTH(serial_number)", "Converts a serial number to a month."),
        "DAY" => ("DAY(serial_number)", "Converts a serial number to a day of the month."),
        "EDATE" => ("EDATE(start_date, months)", "Returns the date offset by a number of months."),
        "EOMONTH" => ("EOMONTH(start_date, months)", "Returns the last day of the month offset by months."),
        "LET" => ("LET(name1, value1, ..., calculation)", "Assigns names to calculation results inside a formula."),
        "LAMBDA" => ("LAMBDA([param1, ...], calculation)", "Creates a custom reusable function."),
        "GROUPBY" => ("GROUPBY(row_fields, values, function, ...)", "Groups and aggregates data along rows."),
        "PIVOTBY" => ("PIVOTBY(row_fields, col_fields, values, function, ...)", "Groups and aggregates data along rows and columns."),
        "MMULT" => ("MMULT(array1, array2)", "Returns the matrix product of two arrays."),
        "MINVERSE" => ("MINVERSE(array)", "Returns the inverse matrix for the matrix stored in an array."),
        "MDETERM" => ("MDETERM(array)", "Returns the matrix determinant of an array."),
        "ISNUMBER" => ("ISNUMBER(value)", "Returns TRUE if the value is a number."),
        "ISBLANK" => ("ISBLANK(value)", "Returns TRUE if the cell is empty."),
        "ISERROR" => ("ISERROR(value)", "Returns TRUE if the value is any error value."),
        _ => match category {
            "Math" => ("(...args)", "Built-in ClearGrid mathematical worksheet function."),
            "Stats" => ("(...args)", "Built-in ClearGrid statistical worksheet function."),
            "Financial" => ("(...args)", "Built-in ClearGrid financial worksheet function."),
            "Lookup" => ("(...args)", "Built-in ClearGrid lookup and reference function."),
            "Text" => ("(...args)", "Built-in ClearGrid text manipulation function."),
            "Date" => ("(...args)", "Built-in ClearGrid date and time function."),
            "Logical" => ("(...args)", "Built-in ClearGrid logical evaluation function."),
            "Engineering" => ("(...args)", "Built-in ClearGrid engineering function."),
            _ => ("(...args)", "Built-in ClearGrid worksheet function."),
        },
    }
}

pub fn search_functions(query: &str, category: &str, limit: usize) -> Vec<FnEntryDto> {
    let q = query.trim().to_ascii_uppercase();
    let cat = category.trim();
    let mut out = Vec::new();
    for entry in fn_catalog::FUNCTION_CATALOG {
        if !cat.is_empty() && cat != "All" && !cat.eq_ignore_ascii_case("Recommended") && !entry.category.eq_ignore_ascii_case(cat) {
            continue;
        }
        if cat.eq_ignore_ascii_case("Recommended") {
            let rec = matches!(
                entry.name,
                "SUM" | "SUMIFS" | "AVERAGE" | "IF" | "XLOOKUP" | "VLOOKUP" | "INDEX" | "MATCH" | "SUMPRODUCT" | "XNPV" | "XIRR" | "COUNTIFS" | "LET" | "FILTER"
            );
            if !rec {
                continue;
            }
        }
        if !q.is_empty() && !entry.name.contains(&q) && !entry.category.to_ascii_uppercase().contains(&q) {
            continue;
        }
        let (sig, desc) = fn_doc(entry.name, entry.category);
        out.push(FnEntryDto {
            name: entry.name.to_owned(),
            category: entry.category.to_owned(),
            signature: sig.to_owned(),
            description: desc.to_owned(),
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

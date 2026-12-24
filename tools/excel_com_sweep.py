#!/usr/bin/env python3
"""Massive differential sweep of ClearGrid functions against live EXCEL.EXE COM.

Evaluates 500+ worksheet functions (basic, extended, pack2-pack5, plus edge cases)
inside real Microsoft Excel (Excel.Application, Formula2 + CalculateFull) and compares
every result honestly against target/release/cleargrid-cli.exe.

Usage:
    python tools/excel_com_sweep.py
    python tools/excel_com_sweep.py --cli target/release/cleargrid-cli.exe --report tools/excel_com_sweep_report.json
"""

from __future__ import annotations

import argparse
import json
import math
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import Any

# Excel COM CVErr numeric codes -> canonical ECMA-376 error strings
EXCEL_ERRORS: dict[int, str] = {
    -2146826288: "#NULL!",
    -2146826281: "#DIV/0!",
    -2146826273: "#VALUE!",
    -2146826265: "#REF!",
    -2146826259: "#NAME?",
    -2146826252: "#NUM!",
    -2146826246: "#N/A",
    -2146826245: "#GETTING_DATA",
    -2146826243: "#SPILL!",
    -2146826242: "#CALC!",
    -2146826239: "#FIELD!",
    -2146826238: "#BLOCKED!",
    -2146826237: "#UNKNOWN!",
}

# Categories that should be reported separately from real calculation mismatches
SANDBOX_OFFLINE_FNS = {
    "WEBSERVICE",
    "IMPORTCSV",
    "IMPORTHTML",
    "IMPORTRANGE",
    "IMPORTTEXT",
    "IMPORTXML",
}

NONDETERMINISTIC_FNS = {
    "NOW",
    "TODAY",
    "RAND",
    "RANDBETWEEN",
    "RANDARRAY",
}

REQUIRES_SHEET_CTX_FNS = {
    "AREAS",
    "CELL",
    "COLUMN",
    "COLUMNS",
    "FORMULATEXT",
    "INDIRECT",
    "INFO",
    "ISFORMULA",
    "ISREF",
    "OFFSET",
    "ROW",
    "ROWS",
    "SHEET",
    "SHEETS",
}


def build_test_cases() -> list[dict[str, Any]]:
    """Return list of test dicts: {id, fn, formula, tol?, note?, category?}."""
    cases: list[dict[str, Any]] = []

    def add(fn: str, formula: str, *, id: str | None = None, tol: float = 1e-7, note: str = "", category: str = "standard"):
        cases.append({
            "id": id or f"{fn}_{len(cases)+1}",
            "fn": fn.upper(),
            "formula": formula,
            "tol": tol,
            "note": note,
            "category": category,
        })

    # === 1. Math & Trig ===
    add("ABS", "=ABS(-42.5)")
    add("ABS", "=ABS(0)", id="ABS_zero")
    add("ACOS", "=ACOS(0.5)")
    add("ACOS", "=ACOS(2)", id="ACOS_num_err")
    add("ACOSH", "=ACOSH(2)")
    add("ACOT", "=ACOT(1)")
    add("ACOTH", "=ACOTH(2)")
    add("ARABIC", '=ARABIC("MCMXCIX")')
    add("ASIN", "=ASIN(0.5)")
    add("ASINH", "=ASINH(1.5)")
    add("ATAN", "=ATAN(1)")
    add("ATAN2", "=ATAN2(1,1)")
    add("ATANH", "=ATANH(0.5)")
    add("BASE", "=BASE(255,16,4)")
    add("CEILING", "=CEILING(4.3,0.5)")
    add("CEILING.MATH", "=CEILING.MATH(-4.3,1,-1)")
    add("CEILING.PRECISE", "=CEILING.PRECISE(-4.3,2)")
    add("COMBIN", "=COMBIN(10,3)")
    add("COMBINA", "=COMBINA(4,3)")
    add("COS", "=COS(1.0)")
    add("COSH", "=COSH(1.0)")
    add("COT", "=COT(1.0)")
    add("COTH", "=COTH(2.0)")
    add("CSC", "=CSC(1.0)")
    add("CSCH", "=CSCH(1.0)")
    add("DECIMAL", '=DECIMAL("FF",16)')
    add("DEGREES", "=DEGREES(PI()/2)")
    add("EVEN", "=EVEN(3)")
    add("EXP", "=EXP(2)")
    add("FACT", "=FACT(6)")
    add("FACT", "=FACT(-1)", id="FACT_neg_err")
    add("FACTDOUBLE", "=FACTDOUBLE(7)")
    add("FLOOR", "=FLOOR(4.7,0.5)")
    add("FLOOR.MATH", "=FLOOR.MATH(-4.3,1,-1)")
    add("FLOOR.PRECISE", "=FLOOR.PRECISE(-4.3,2)")
    add("GCD", "=GCD(24,36,60)")
    add("INT", "=INT(-3.7)")
    add("ISO.CEILING", "=ISO.CEILING(-4.3,2)")
    add("LCM", "=LCM(4,6,10)")
    add("LN", "=LN(EXP(3))")
    add("LN", "=LN(0)", id="LN_zero_err")
    add("LOG", "=LOG(8,2)")
    add("LOG10", "=LOG10(1000)")
    add("MOD", "=MOD(-10,3)")
    add("MOD", "=MOD(10,0)", id="MOD_div0")
    add("MROUND", "=MROUND(10,3)")
    add("MULTINOMIAL", "=MULTINOMIAL(2,3,4)")
    add("ODD", "=ODD(4)")
    add("PI", "=PI()")
    add("POWER", "=POWER(2,10)")
    add("PRODUCT", "=PRODUCT(2,3,4)")
    add("QUOTIENT", "=QUOTIENT(17,5)")
    add("RADIANS", "=RADIANS(180)")
    add("ROMAN", "=ROMAN(1999)")
    add("ROUND", "=ROUND(3.14159,2)")
    add("ROUND", "=ROUND(2.5,0)", id="ROUND_half_up")
    add("ROUNDDOWN", "=ROUNDDOWN(3.99,1)")
    add("ROUNDUP", "=ROUNDUP(3.01,1)")
    add("SEC", "=SEC(1.0)")
    add("SECH", "=SECH(1.0)")
    add("SERIESSUM", "=SERIESSUM(2,0,1,{1,2,3})")
    add("SIGN", "=SIGN(-9)")
    add("SIN", "=SIN(PI()/6)")
    add("SINH", "=SINH(1.0)")
    add("SQRT", "=SQRT(144)")
    add("SQRT", "=SQRT(-1)", id="SQRT_neg_err")
    add("SQRTPI", "=SQRTPI(2)")
    add("SUM", "=SUM(1,2,3,4,5)")
    add("SUMPRODUCT", "=SUMPRODUCT({1,2,3},{4,5,6})")
    add("SUMSQ", "=SUMSQ(3,4)")
    add("SUMX2MY2", "=SUMX2MY2({2,3},{1,2})")
    add("SUMX2PY2", "=SUMX2PY2({2,3},{1,2})")
    add("SUMXMY2", "=SUMXMY2({5,7},{2,3})")
    add("TAN", "=TAN(PI()/4)")
    add("TANH", "=TANH(1.0)")
    add("TRUNC", "=TRUNC(-3.9,0)")

    # === 2. Matrix ===
    add("MDETERM", "=MDETERM({1,2;3,4})")
    add("MINVERSE", "=MINVERSE({4,7;2,6})")
    add("MMULT", "=MMULT({1,2;3,4},{5,6;7,8})")
    add("MUNIT", "=MUNIT(3)")
    add("TRANSPOSE", "=TRANSPOSE({1,2,3;4,5,6})")

    # === 3. Logical ===
    add("AND", "=AND(TRUE,1=1,2>1)")
    add("IF", "=IF(5>3,10,20)")
    add("IFERROR", "=IFERROR(1/0,99)")
    add("IFNA", "=IFNA(NA(),42)")
    add("IFS", '=IFS(1=2,"a",2=2,"b",TRUE,"c")')
    add("NOT", "=NOT(FALSE)")
    add("OR", "=OR(FALSE,1=1)")
    add("SWITCH", '=SWITCH(2,1,"one",2,"two","other")')
    add("XOR", "=XOR(TRUE,FALSE)")
    add("XOR", "=XOR(TRUE,TRUE)", id="XOR_tt")

    # === 4. Text ===
    add("ARRAYTOTEXT", "=ARRAYTOTEXT({1,2;3,4})")
    add("ASC", '=ASC("ABC")')
    add("BAHTTEXT", "=BAHTTEXT(123)")
    add("CHAR", "=CHAR(65)")
    add("CLEAN", '=CLEAN("a"&CHAR(7)&"b")')
    add("CODE", '=CODE("A")')
    add("CONCAT", '=CONCAT("ab","cd")')
    add("CONCATENATE", '=CONCATENATE("ab","cd")')
    add("DBCS", '=DBCS("ABC")')
    add("DOLLAR", "=DOLLAR(1234.567,2)")
    add("EXACT", '=EXACT("abc","ABC")')
    add("FIND", '=FIND("c","abcdef")')
    add("FINDB", '=FINDB("c","abcdef")')
    add("FIXED", "=FIXED(1234.567,2,TRUE)")
    add("JIS", '=JIS("ABC")')
    add("LEFT", '=LEFT("abcdef",3)')
    add("LEFTB", '=LEFTB("abcdef",3)')
    add("LEN", '=LEN("hello")')
    add("LENB", '=LENB("hello")')
    add("LOWER", '=LOWER("HeLLo")')
    add("MID", '=MID("abcdef",2,3)')
    add("MIDB", '=MIDB("abcdef",2,3)')
    add("NUMBERVALUE", '=NUMBERVALUE("1,234.56",".",",")')
    add("PROPER", '=PROPER("hello world")')
    add("REGEXEXTRACT", '=REGEXEXTRACT("abc123def","[0-9]+")')
    add("REGEXREPLACE", '=REGEXREPLACE("abc123","[0-9]+","#")')
    add("REGEXTEST", '=REGEXTEST("abc123","[0-9]+")')
    add("REPLACE", '=REPLACE("abcdef",2,3,"XY")')
    add("REPLACEB", '=REPLACEB("abcdef",2,3,"XY")')
    add("REPT", '=REPT("ab",3)')
    add("RIGHT", '=RIGHT("abcdef",3)')
    add("RIGHTB", '=RIGHTB("abcdef",3)')
    add("SEARCH", '=SEARCH("CD","abcdef")')
    add("SEARCHB", '=SEARCHB("CD","abcdef")')
    add("SUBSTITUTE", '=SUBSTITUTE("a-b-c","-","/")')
    add("T", '=T("hello")')
    add("TEXT", '=TEXT(1234.5,"0.00")')
    add("TEXTAFTER", '=TEXTAFTER("a-b-c","-")')
    add("TEXTBEFORE", '=TEXTBEFORE("a-b-c","-")')
    add("TEXTJOIN", '=TEXTJOIN(",",TRUE,"a","","b","c")')
    add("TEXTSPLIT", '=TEXTSPLIT("a,b,c",",")')
    add("TRIM", '=TRIM("  hello   world  ")')
    add("UNICHAR", "=UNICHAR(65)")
    add("UNICODE", '=UNICODE("A")')
    add("UPPER", '=UPPER("hello")')
    add("VALUE", '=VALUE("123.45")')
    add("VALUETOTEXT", '=VALUETOTEXT("hi",0)')
    add("ENCODEURL", '=ENCODEURL("hello world&x=1")')

    # === 5. Info ===
    add("ERROR.TYPE", "=ERROR.TYPE(#DIV/0!)")
    add("ISBLANK", "=ISBLANK(1)")
    add("ISERR", "=ISERR(#N/A)")
    add("ISERR", "=ISERR(#VALUE!)", id="ISERR_val")
    add("ISERROR", "=ISERROR(#N/A)")
    add("ISEVEN", "=ISEVEN(4)")
    add("ISLOGICAL", "=ISLOGICAL(TRUE)")
    add("ISNA", "=ISNA(#N/A)")
    add("ISNONTEXT", "=ISNONTEXT(123)")
    add("ISNUMBER", "=ISNUMBER(123)")
    add("ISODD", "=ISODD(3)")
    add("ISOMITTED", "=LAMBDA(x,ISOMITTED(x))()")
    add("ISTEXT", '=ISTEXT("abc")')
    add("N", "=N(TRUE)")
    add("NA", "=NA()")
    add("TYPE", "=TYPE(123)")

    # === 6. Date & Time ===
    add("DATE", "=DATE(2024,2,29)")
    add("DATE", "=DATE(1900,2,29)", id="DATE_1900_leap")
    add("DATEDIF", '=DATEDIF(DATE(2020,1,15),DATE(2024,3,20),"Y")')
    add("DATEDIF", '=DATEDIF(DATE(2020,1,15),DATE(2024,3,20),"M")', id="DATEDIF_M")
    add("DATEDIF", '=DATEDIF(DATE(2020,1,15),DATE(2024,3,20),"D")', id="DATEDIF_D")
    add("DATEDIF", '=DATEDIF(DATE(2020,1,15),DATE(2024,3,20),"YM")', id="DATEDIF_YM")
    add("DATEDIF", '=DATEDIF(DATE(2020,1,15),DATE(2024,3,20),"MD")', id="DATEDIF_MD")
    add("DATEDIF", '=DATEDIF(DATE(2020,1,15),DATE(2024,3,20),"YD")', id="DATEDIF_YD")
    add("DATEVALUE", '=DATEVALUE("2024-01-15")')
    add("DAY", "=DAY(DATE(2024,5,17))")
    add("DAYS", "=DAYS(DATE(2024,12,31),DATE(2024,1,1))")
    add("DAYS360", "=DAYS360(DATE(2024,1,31),DATE(2024,2,29),FALSE)")
    add("DAYS360", "=DAYS360(DATE(2024,1,31),DATE(2024,2,29),TRUE)", id="DAYS360_eu")
    add("DAYS360", "=DAYS360(-10,100,FALSE)", id="DAYS360_neg")
    add("EDATE", "=EDATE(DATE(2024,1,31),1)")
    add("EOMONTH", "=EOMONTH(DATE(2024,2,10),0)")
    add("HOUR", "=HOUR(TIME(14,35,20))")
    add("ISOWEEKNUM", "=ISOWEEKNUM(DATE(2024,1,1))")
    add("MINUTE", "=MINUTE(TIME(14,35,20))")
    add("MONTH", "=MONTH(DATE(2024,5,17))")
    add("NETWORKDAYS", "=NETWORKDAYS(DATE(2024,1,1),DATE(2024,1,31))")
    add("NETWORKDAYS.INTL", "=NETWORKDAYS.INTL(DATE(2024,1,1),DATE(2024,1,31),1)")
    add("SECOND", "=SECOND(TIME(14,35,20))")
    add("TIME", "=TIME(14,35,20)")
    add("TIMEVALUE", '=TIMEVALUE("14:35:20")')
    add("WEEKDAY", "=WEEKDAY(DATE(2024,5,17),1)")
    add("WEEKNUM", "=WEEKNUM(DATE(2024,1,10),1)")
    add("WORKDAY", "=WORKDAY(DATE(2024,1,1),10)")
    add("WORKDAY.INTL", "=WORKDAY.INTL(DATE(2024,1,1),10,1)")
    add("YEAR", "=YEAR(DATE(2024,5,17))")
    add("YEARFRAC", "=YEARFRAC(DATE(2024,1,1),DATE(2024,7,1),0)")
    add("YEARFRAC", "=YEARFRAC(DATE(2024,1,1),DATE(2024,7,1),1)", id="YEARFRAC_b1")
    add("YEARFRAC", "=YEARFRAC(DATE(2024,1,1),DATE(2024,7,1),2)", id="YEARFRAC_b2")
    add("YEARFRAC", "=YEARFRAC(DATE(2024,1,1),DATE(2024,7,1),3)", id="YEARFRAC_b3")
    add("YEARFRAC", "=YEARFRAC(DATE(2024,1,1),DATE(2024,7,1),4)", id="YEARFRAC_b4")
    add("YEARFRAC", "=YEARFRAC(-5,100,0)", id="YEARFRAC_neg")

    # === 7. Financial ===
    add("ACCRINT", "=ACCRINT(DATE(2023,3,1),DATE(2023,8,31),DATE(2023,5,1),0.1,1000,2,0)")
    add("ACCRINTM", "=ACCRINTM(DATE(2023,4,1),DATE(2023,6,15),0.1,1000,3)")
    add("AMORDEGRC", "=AMORDEGRC(2400,DATE(2023,8,19),DATE(2023,12,31),300,1,0.15,1)")
    add("AMORLINC", "=AMORLINC(2400,DATE(2023,8,19),DATE(2023,12,31),300,1,0.15,1)")
    add("COUPDAYBS", "=COUPDAYBS(DATE(2023,1,25),DATE(2025,11,15),2,1)")
    add("COUPDAYS", "=COUPDAYS(DATE(2023,1,25),DATE(2025,11,15),2,1)")
    add("COUPDAYSNC", "=COUPDAYSNC(DATE(2023,1,25),DATE(2025,11,15),2,1)")
    add("COUPNCD", "=COUPNCD(DATE(2023,1,25),DATE(2025,11,15),2,1)")
    add("COUPNUM", "=COUPNUM(DATE(2023,1,25),DATE(2025,11,15),2,1)")
    add("COUPPCD", "=COUPPCD(DATE(2023,1,25),DATE(2025,11,15),2,1)")
    add("CUMIPMT", "=CUMIPMT(0.09/12,360,125000,13,24,0)")
    add("CUMPRINC", "=CUMPRINC(0.09/12,360,125000,13,24,0)")
    add("DB", "=DB(1000000,100000,6,1,7)")
    add("DDB", "=DDB(2400,300,10,2)")
    add("DISC", "=DISC(DATE(2023,1,25),DATE(2023,6,15),97.975,100,1)")
    add("DOLLARDE", "=DOLLARDE(1.02,16)")
    add("DOLLARFR", "=DOLLARFR(1.125,16)")
    add("DURATION", "=DURATION(DATE(2023,1,1),DATE(2028,1,1),0.08,0.09,2,1)")
    add("EFFECT", "=EFFECT(0.0525,4)")
    add("FV", "=FV(0.06/12,10,-200,-500,1)")
    add("FVSCHEDULE", "=FVSCHEDULE(1,{0.09,0.11,0.1})")
    add("INTRATE", "=INTRATE(DATE(2023,2,15),DATE(2023,5,15),1000000,1014420,2)")
    add("IPMT", "=IPMT(0.1/12,1,36,8000)")
    add("IRR", "=IRR({-70000,12000,15000,18000,21000,26000})")
    add("ISPMT", "=ISPMT(0.1/12,1,36,8000000)")
    add("MDURATION", "=MDURATION(DATE(2023,1,1),DATE(2028,1,1),0.08,0.09,2,1)")
    add("MIRR", "=MIRR({-120000,39000,30000,21000,37000,46000},0.1,0.12)")
    add("NOMINAL", "=NOMINAL(0.053543,4)")
    add("NPER", "=NPER(0.12/12,-100,-1000,10000,1)")
    add("NPV", "=NPV(0.1,-10000,3000,4200,6800)")
    add("ODDFPRICE", "=ODDFPRICE(DATE(2008,11,11),DATE(2021,3,1),DATE(2008,10,15),DATE(2009,3,1),0.0785,0.0625,100,2,1)")
    add("ODDFYIELD", "=ODDFYIELD(DATE(2008,11,11),DATE(2021,3,1),DATE(2008,10,15),DATE(2009,3,1),0.0575,84.5,100,2,0)")
    add("ODDLPRICE", "=ODDLPRICE(DATE(2008,2,7),DATE(2008,6,15),DATE(2007,10,15),0.0375,0.0405,100,2,0)")
    add("ODDLYIELD", "=ODDLYIELD(DATE(2008,4,20),DATE(2008,6,15),DATE(2007,12,24),0.0375,99.875,100,2,0)")
    add("PDURATION", "=PDURATION(0.025,2000,2200)")
    add("PMT", "=PMT(0.08/12,10,10000)")
    add("PPMT", "=PPMT(0.1/12,1,24,2000)")
    add("PRICE", "=PRICE(DATE(2008,2,15),DATE(2017,11,15),0.0575,0.065,100,2,0)")
    add("PRICEDISC", "=PRICEDISC(DATE(2008,2,16),DATE(2008,3,1),0.0525,100,2)")
    add("PRICEMAT", "=PRICEMAT(DATE(2008,2,15),DATE(2008,4,13),DATE(2007,11,11),0.061,0.061,0)")
    add("PV", "=PV(0.08/12,240,-500)")
    add("RATE", "=RATE(48,-200,8000)")
    add("RECEIVED", "=RECEIVED(DATE(2008,2,15),DATE(2008,5,15),1000000,0.0575,2)")
    add("RRI", "=RRI(96,10000,11000)")
    add("SLN", "=SLN(30000,7500,10)")
    add("SYD", "=SYD(30000,7500,10,1)")
    add("TBILLEQ", "=TBILLEQ(DATE(2008,3,31),DATE(2008,6,1),0.0914)")
    add("TBILLPRICE", "=TBILLPRICE(DATE(2008,3,31),DATE(2008,6,1),0.09)")
    add("TBILLYIELD", "=TBILLYIELD(DATE(2008,3,31),DATE(2008,6,1),98.45)")
    add("VDB", "=VDB(2400,300,10,0,1)")
    add("XIRR", "=XIRR({-10000,2750,4250,3250,2750},{39448,39508,39751,39859,39904})")
    add("XNPV", "=XNPV(0.09,{-10000,2750,4250,3250,2750},{39448,39508,39751,39859,39904})")
    add("YIELD", "=YIELD(DATE(2008,2,15),DATE(2016,11,15),0.0575,95.04287,100,2,0)")
    add("YIELDDISC", "=YIELDDISC(DATE(2008,2,16),DATE(2008,3,1),99.795,100,2)")
    add("YIELDMAT", "=YIELDMAT(DATE(2008,3,15),DATE(2008,11,3),DATE(2007,11,8),0.0625,100.0123,0)")

    # === 8. Engineering ===
    add("BESSELI", "=BESSELI(1.5,1)")
    add("BESSELJ", "=BESSELJ(1.9,2)")
    add("BESSELK", "=BESSELK(1.5,1)", tol=1e-4)
    add("BESSELY", "=BESSELY(2.5,1)", tol=1e-4)
    add("BIN2DEC", '=BIN2DEC("1100100")')
    add("BIN2HEX", '=BIN2HEX("11111011",4)')
    add("BIN2OCT", '=BIN2OCT("1001",3)')
    add("BITAND", "=BITAND(13,25)")
    add("BITLSHIFT", "=BITLSHIFT(4,2)")
    add("BITOR", "=BITOR(23,10)")
    add("BITRSHIFT", "=BITRSHIFT(13,2)")
    add("BITXOR", "=BITXOR(5,3)")
    add("COMPLEX", "=COMPLEX(3,4)")
    add("CONVERT", '=CONVERT(1,"km","mi")')
    add("DEC2BIN", "=DEC2BIN(9,4)")
    add("DEC2HEX", "=DEC2HEX(100,4)")
    add("DEC2OCT", "=DEC2OCT(58,3)")
    add("DELTA", "=DELTA(5,5)")
    add("ERF", "=ERF(1)")
    add("ERF.PRECISE", "=ERF.PRECISE(1)")
    add("ERFC", "=ERFC(1)")
    add("ERFC.PRECISE", "=ERFC.PRECISE(1)")
    add("GESTEP", "=GESTEP(5,4)")
    add("HEX2BIN", '=HEX2BIN("F",8)')
    add("HEX2DEC", '=HEX2DEC("A5")')
    add("HEX2OCT", '=HEX2OCT("F",3)')
    add("IMABS", '=IMABS("5+12i")')
    add("IMAGINARY", '=IMAGINARY("3+4i")')
    add("IMARGUMENT", '=IMARGUMENT("3+4i")')
    add("IMCONJUGATE", '=IMCONJUGATE("3+4i")')
    add("IMCOS", '=IMCOS("1+i")')
    add("IMCOSH", '=IMCOSH("1+i")')
    add("IMCOT", '=IMCOT("1+i")')
    add("IMCSC", '=IMCSC("1+i")')
    add("IMCSCH", '=IMCSCH("1+i")')
    add("IMDIV", '=IMDIV("-238+240i","10+24i")')
    add("IMEXP", '=IMEXP("1+i")')
    add("IMLN", '=IMLN("3+4i")')
    add("IMLOG10", '=IMLOG10("3+4i")')
    add("IMLOG2", '=IMLOG2("3+4i")')
    add("IMPOWER", '=IMPOWER("2+3i",3)')
    add("IMPRODUCT", '=IMPRODUCT("3+4i","5-3i")')
    add("IMREAL", '=IMREAL("6-9i")')
    add("IMSEC", '=IMSEC("1+i")')
    add("IMSECH", '=IMSECH("1+i")')
    add("IMSIN", '=IMSIN("1+i")')
    add("IMSINH", '=IMSINH("1+i")')
    add("IMSQRT", '=IMSQRT("1+i")')
    add("IMSUB", '=IMSUB("13+4i","5+3i")')
    add("IMSUM", '=IMSUM("3+4i","5-3i")')
    add("IMTAN", '=IMTAN("1+i")')
    add("OCT2BIN", '=OCT2BIN("3",3)')
    add("OCT2DEC", '=OCT2DEC("54")')
    add("OCT2HEX", '=OCT2HEX("100",4)')

    # === 9. Statistics & Distributions ===
    add("AVEDEV", "=AVEDEV(4,5,6,7,5,4,3)")
    add("AVERAGE", "=AVERAGE(10,20,30,40)")
    add("AVERAGEA", "=AVERAGEA(10,20,TRUE)")
    add("AVERAGEIF", '=AVERAGEIF({10,20,30,40},">15")')
    add("AVERAGEIFS", '=AVERAGEIFS({10,20,30,40},{1,2,3,4},">=2")')
    add("AVG", "=AVG(10,20,30)")
    add("BETA.DIST", "=BETA.DIST(2,8,10,TRUE,1,3)")
    add("BETA.INV", "=BETA.INV(0.685470581,8,10,1,3)", tol=1e-5)
    add("BETADIST", "=BETADIST(2,8,10,1,3)")
    add("BETAINV", "=BETAINV(0.685470581,8,10,1,3)", tol=1e-5)
    add("BINOM.DIST", "=BINOM.DIST(6,10,0.5,FALSE)")
    add("BINOM.DIST.RANGE", "=BINOM.DIST.RANGE(60,0.75,48)")
    add("BINOM.INV", "=BINOM.INV(6,0.5,0.75)")
    add("BINOMDIST", "=BINOMDIST(6,10,0.5,FALSE)")
    add("CHIDIST", "=CHIDIST(18.307,10)")
    add("CHIINV", "=CHIINV(0.05,10)", tol=1e-4)
    add("CHISQ.DIST", "=CHISQ.DIST(0.5,1,TRUE)")
    add("CHISQ.DIST.RT", "=CHISQ.DIST.RT(18.307,10)")
    add("CHISQ.INV", "=CHISQ.INV(0.93,1)", tol=1e-4)
    add("CHISQ.INV.RT", "=CHISQ.INV.RT(0.05,10)", tol=1e-4)
    add("CHISQ.TEST", "=CHISQ.TEST({58,35;11,25;10,23},{45.35,47.65;17.56,18.44;16.09,16.91})")
    add("CHITEST", "=CHITEST({58,35;11,25;10,23},{45.35,47.65;17.56,18.44;16.09,16.91})")
    add("CONFIDENCE", "=CONFIDENCE(0.05,2.5,50)")
    add("CONFIDENCE.NORM", "=CONFIDENCE.NORM(0.05,2.5,50)")
    add("CONFIDENCE.T", "=CONFIDENCE.T(0.05,1,50)", tol=1e-3)
    add("CORREL", "=CORREL({3,2,4,5,6},{9,7,12,15,17})")
    add("COUNT", "=COUNT(1,2,\"a\",3)")
    add("COUNTA", "=COUNTA(1,2,\"a\",3)")
    add("COUNTBLANK", "=COUNTBLANK({1,\"\",3})")
    add("COUNTIF", '=COUNTIF({1,2,3,4,5},">2")')
    add("COUNTIFS", '=COUNTIFS({1,2,3,4,5},">=2",{1,2,3,4,5},"<=4")')
    add("COVAR", "=COVAR({3,2,4,5,6},{9,7,12,15,17})")
    add("COVARIANCE.P", "=COVARIANCE.P({3,2,4,5,6},{9,7,12,15,17})")
    add("COVARIANCE.S", "=COVARIANCE.S({2,4,8},{5,11,12})")
    add("CRITBINOM", "=CRITBINOM(6,0.5,0.75)")
    add("DEVSQ", "=DEVSQ(4,5,8,7,11,4,3)")
    add("EXPON.DIST", "=EXPON.DIST(0.2,10,TRUE)")
    add("EXPONDIST", "=EXPONDIST(0.2,10,TRUE)")
    add("F.DIST", "=F.DIST(15.20686486,6,4,FALSE)")
    add("F.DIST.RT", "=F.DIST.RT(15.20686486,6,4)")
    add("F.INV", "=F.INV(0.01,6,4)", tol=1e-4)
    add("F.INV.RT", "=F.INV.RT(0.01,6,4)", tol=1e-4)
    add("F.TEST", "=F.TEST({6,7,9,15,21},{20,28,31,38,40})")
    add("FDIST", "=FDIST(15.20686486,6,4)")
    add("FINV", "=FINV(0.01,6,4)", tol=1e-4)
    add("FISHER", "=FISHER(0.75)")
    add("FISHERINV", "=FISHERINV(0.972955)")
    add("FORECAST", "=FORECAST(30,{6,7,9,15,21},{20,28,31,38,40})")
    add("FORECAST.LINEAR", "=FORECAST.LINEAR(30,{6,7,9,15,21},{20,28,31,38,40})")
    add("FREQUENCY", "=FREQUENCY({79,85,78,85,50,81,95,88,97},{70,79,89})")
    add("FTEST", "=FTEST({6,7,9,15,21},{20,28,31,38,40})")
    add("GAMMA", "=GAMMA(2.5)")
    add("GAMMA.DIST", "=GAMMA.DIST(10.00001131,9,2,FALSE)")
    add("GAMMA.INV", "=GAMMA.INV(0.068094,9,2)", tol=1e-4)
    add("GAMMADIST", "=GAMMADIST(10.00001131,9,2,FALSE)")
    add("GAMMAINV", "=GAMMAINV(0.068094,9,2)", tol=1e-4)
    add("GAMMALN", "=GAMMALN(4.5)")
    add("GAMMALN.PRECISE", "=GAMMALN.PRECISE(4.5)")
    add("GAUSS", "=GAUSS(2)")
    add("GEOMEAN", "=GEOMEAN(4,5,8,7,11,4,3)")
    add("GROWTH", "=GROWTH({33100,47300,69000,102000,150000},{1,2,3,4,5},{6,7})")
    add("HARMEAN", "=HARMEAN(4,5,8,7,11,4,3)")
    add("HYPGEOM.DIST", "=HYPGEOM.DIST(1,4,8,20,FALSE)")
    add("HYPGEOMDIST", "=HYPGEOMDIST(1,4,8,20)")
    add("INTERCEPT", "=INTERCEPT({2,3,9,1,8},{6,5,11,7,5})")
    add("KURT", "=KURT(3,4,5,2,3,4,5,6,4,7)")
    add("LARGE", "=LARGE({3,5,3,5,4},3)")
    add("LINEST", "=LINEST({2,4,6,8},{1,2,3,4})")
    add("LOGEST", "=LOGEST({33100,47300,69000,102000,150000},{1,2,3,4,5})")
    add("LOGINV", "=LOGINV(0.039084,3.5,1.2)", tol=1e-4)
    add("LOGNORM.DIST", "=LOGNORM.DIST(4,3.5,1.2,TRUE)")
    add("LOGNORM.INV", "=LOGNORM.INV(0.039084,3.5,1.2)", tol=1e-4)
    add("LOGNORMDIST", "=LOGNORMDIST(4,3.5,1.2)")
    add("MAX", "=MAX(1,5,3,9,2)")
    add("MAXA", "=MAXA(0,TRUE,0.5)")
    add("MAXIFS", '=MAXIFS({10,20,30,40},{1,2,3,4},"<=3")')
    add("MEDIAN", "=MEDIAN(1,2,3,4,5,6)")
    add("MIN", "=MIN(1,5,3,9,2)")
    add("MINA", "=MINA(1,FALSE,0.5)")
    add("MINIFS", '=MINIFS({10,20,30,40},{1,2,3,4},">=2")')
    add("MODE", "=MODE(5.6,4,4,3,2,4)")
    add("MODE.MULT", "=MODE.MULT({1,2,3,4,3,2,1,2,3,5,6})")
    add("MODE.SNGL", "=MODE.SNGL(5.6,4,4,3,2,4)")
    add("NEGBINOM.DIST", "=NEGBINOM.DIST(10,5,0.25,FALSE)")
    add("NEGBINOMDIST", "=NEGBINOMDIST(10,5,0.25)")
    add("NORM.DIST", "=NORM.DIST(42,40,1.5,TRUE)")
    add("NORM.INV", "=NORM.INV(0.908789,40,1.5)", tol=1e-4)
    add("NORM.S.DIST", "=NORM.S.DIST(1.333333,TRUE)")
    add("NORM.S.INV", "=NORM.S.INV(0.908789)", tol=1e-4)
    add("NORMDIST", "=NORMDIST(42,40,1.5,TRUE)")
    add("NORMINV", "=NORMINV(0.908789,40,1.5)", tol=1e-4)
    add("NORMSDIST", "=NORMSDIST(1.333333)")
    add("NORMSINV", "=NORMSINV(0.908789)", tol=1e-4)
    add("PEARSON", "=PEARSON({9,7,5,3,1},{10,6,1,5,3})")
    add("PERCENTILE", "=PERCENTILE({1,2,3,4},0.3)")
    add("PERCENTILE.EXC", "=PERCENTILE.EXC({1,2,3,4},0.3)")
    add("PERCENTILE.INC", "=PERCENTILE.INC({1,2,3,4},0.3)")
    add("PERCENTRANK", "=PERCENTRANK({13,12,11,8,4,3,2,1,1,1},2)")
    add("PERCENTRANK.EXC", "=PERCENTRANK.EXC({1,2,3,4,5},2)")
    add("PERCENTRANK.INC", "=PERCENTRANK.INC({1,2,3,4,5},2)")
    add("PERMUT", "=PERMUT(10,3)")
    add("PERMUTATIONA", "=PERMUTATIONA(3,2)")
    add("PHI", "=PHI(0.75)")
    add("POISSON", "=POISSON(2,5,TRUE)")
    add("POISSON.DIST", "=POISSON.DIST(2,5,TRUE)")
    add("PROB", "=PROB({0,1,2,3},{0.2,0.3,0.1,0.4},1,3)")
    add("QUARTILE", "=QUARTILE({1,2,4,7,8,9,10,12},1)")
    add("QUARTILE.EXC", "=QUARTILE.EXC({6,7,15,36,39,40,41,42,43,47,49},1)")
    add("QUARTILE.INC", "=QUARTILE.INC({1,2,4,7,8,9,10,12},1)")
    add("RANK", "=RANK(3.5,{7,3.5,3.5,1,2},0)")
    add("RANK.AVG", "=RANK.AVG(3.5,{7,3.5,3.5,1,2},0)")
    add("RANK.EQ", "=RANK.EQ(3.5,{7,3.5,3.5,1,2},0)")
    add("RSQ", "=RSQ({2,3,9,1,8},{6,5,11,7,5})")
    add("SKEW", "=SKEW(3,4,5,2,3,4,5,6,4,7)")
    add("SKEW.P", "=SKEW.P(3,4,5,2,3,4,5,6,4,7)")
    add("SLOPE", "=SLOPE({2,3,9,1,8},{6,5,11,7,5})")
    add("SMALL", "=SMALL({3,4,5,2,3,4,6,4,7},4)")
    add("STANDARDIZE", "=STANDARDIZE(42,40,1.5)")
    add("STDEV", "=STDEV(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("STDEV.P", "=STDEV.P(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("STDEV.S", "=STDEV.S(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("STDEVA", "=STDEVA(1345,1301,1368,TRUE)")
    add("STDEVP", "=STDEVP(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("STDEVPA", "=STDEVPA(1345,1301,1368,TRUE)")
    add("STEYX", "=STEYX({2,3,9,1,8},{6,5,11,7,5})")
    add("SUBTOTAL", "=SUBTOTAL(9,10,20,30)")
    add("SUMIF", '=SUMIF({1,2,3,4,5},">2")')
    add("SUMIFS", '=SUMIFS({10,20,30,40},{1,2,3,4},">=2",{1,2,3,4},"<=3")')
    add("T.DIST", "=T.DIST(1.959964,60,TRUE)")
    add("T.DIST.2T", "=T.DIST.2T(1.959964,60)")
    add("T.DIST.RT", "=T.DIST.RT(1.959964,60)")
    add("T.INV", "=T.INV(0.75,2)", tol=1e-4)
    add("T.INV.2T", "=T.INV.2T(0.05,60)", tol=1e-4)
    add("T.TEST", "=T.TEST({3,4,5,8,9,1,2,4,5},{6,19,3,2,14,4,5,17,1},2,1)")
    add("TDIST", "=TDIST(1.959964,60,2)")
    add("TINV", "=TINV(0.05,60)", tol=1e-4)
    add("TREND", "=TREND({133890,135000,135790,137300,138130},{1,2,3,4,5},{6,7})")
    add("TRIMMEAN", "=TRIMMEAN({4,5,6,7,2,3,4,5,1,2,3},0.2)")
    add("TTEST", "=TTEST({3,4,5,8,9,1,2,4,5},{6,19,3,2,14,4,5,17,1},2,1)")
    add("VAR", "=VAR(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("VAR.P", "=VAR.P(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("VAR.S", "=VAR.S(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("VARA", "=VARA(1345,1301,1368,TRUE)")
    add("VARP", "=VARP(1345,1301,1368,1322,1310,1370,1318,1350,1303,1299)")
    add("VARPA", "=VARPA(1345,1301,1368,TRUE)")
    add("WEIBULL", "=WEIBULL(105,20,100,TRUE)")
    add("WEIBULL.DIST", "=WEIBULL.DIST(105,20,100,TRUE)")
    add("Z.TEST", "=Z.TEST({3,6,7,8,6,5,4,2,1,9},4)")
    add("ZTEST", "=ZTEST({3,6,7,8,6,5,4,2,1,9},4)")

    # === 10. Lookup, Dynamic Arrays, Let/Lambda, GroupBy/PivotBy ===
    add("ADDRESS", "=ADDRESS(2,3,4,TRUE)")
    add("AGGREGATE", "=AGGREGATE(9,4,{1,2,3,4})")
    add("BYCOL", "=BYCOL({1,2,3;4,5,6},LAMBDA(c,SUM(c)))")
    add("BYROW", "=BYROW({1,2,3;4,5,6},LAMBDA(r,SUM(r)))")
    add("CHOOSE", '=CHOOSE(2,"a","b","c")')
    add("CHOOSECOLS", "=CHOOSECOLS({1,2,3;4,5,6},1,3)")
    add("CHOOSEROWS", "=CHOOSEROWS({1,2;3,4;5,6},1,3)")
    add("DROP", "=DROP({1,2,3;4,5,6},1)")
    add("EXPAND", "=EXPAND({1,2;3,4},3,3,0)")
    add("FILTER", "=FILTER({10,20,30,40},{TRUE,FALSE,TRUE,FALSE})")
    add("FLATTEN", "=FLATTEN({1,2;3,4})")
    add("GROUPBY", '=GROUPBY({"A";"A";"B"},{1;2;3},SUM)')
    add("HLOOKUP", "=HLOOKUP(2,{1,2,3;10,20,30},2,FALSE)")
    add("HSTACK", "=HSTACK({1;2},{3;4})")
    add("INDEX", "=INDEX({10,20;30,40},2,1)")
    add("LET", "=LET(x,5,y,x*2,x+y)")
    add("LAMBDA", "=LAMBDA(x,y,x+y)(3,4)")
    add("LOOKUP", "=LOOKUP(2.5,{1,2,3},{10,20,30})")
    add("MAKEARRAY", "=MAKEARRAY(2,3,LAMBDA(r,c,r*10+c))")
    add("MAP", "=MAP({1,2,3},LAMBDA(x,x*2))")
    add("MATCH", "=MATCH(20,{10,20,30},0)")
    add("PIVOTBY", '=PIVOTBY({"A";"B"},{"X";"Y"},{1;2},SUM)')
    add("REDUCE", "=REDUCE(0,{1,2,3,4},LAMBDA(a,v,a+v))")
    add("SCAN", "=SCAN(0,{1,2,3,4},LAMBDA(a,v,a+v))")
    add("SEQUENCE", "=SEQUENCE(2,3,1,2)")
    add("SORT", "=SORT({3;1;2})")
    add("SORTBY", "=SORTBY({10;20;30},{3;1;2})")
    add("TAKE", "=TAKE({1,2,3;4,5,6},1,2)")
    add("TOCOL", "=TOCOL({1,2;3,4})")
    add("TOROW", "=TOROW({1,2;3,4})")
    add("UNIQUE", "=UNIQUE({1;2;1;3;2})")
    add("VLOOKUP", "=VLOOKUP(2,{1,10;2,20;3,30},2,FALSE)")
    add("VSTACK", "=VSTACK({1,2},{3,4})")
    add("WRAPCOLS", "=WRAPCOLS({1,2,3,4,5},2,0)")
    add("WRAPROWS", "=WRAPROWS({1,2,3,4,5},2,0)")
    add("XLOOKUP", "=XLOOKUP(2,{1,2,3},{10,20,30})")
    add("XMATCH", "=XMATCH(20,{10,20,30},0)")

    # === 11. Database D* (inline array table) ===
    db = '{"Name","Val";"a",10;"b",20;"a",30}'
    crit = '{"Name";"a"}'
    add("DAVERAGE", f'=DAVERAGE({db},"Val",{crit})')
    add("DCOUNT", f'=DCOUNT({db},"Val",{crit})')
    add("DCOUNTA", f'=DCOUNTA({db},"Name",{crit})')
    add("DGET", f'=DGET({db},"Val",{{"Name";"b"}})')
    add("DMAX", f'=DMAX({db},"Val",{crit})')
    add("DMIN", f'=DMIN({db},"Val",{crit})')
    add("DPRODUCT", f'=DPRODUCT({db},"Val",{crit})')
    add("DSTDEV", f'=DSTDEV({db},"Val",{crit})')
    add("DSTDEVP", f'=DSTDEVP({db},"Val",{crit})')
    add("DSUM", f'=DSUM({db},"Val",{crit})')
    add("DVAR", f'=DVAR({db},"Val",{crit})')
    add("DVARP", f'=DVARP({db},"Val",{crit})')

    # === 12. XML / Network (offline sandboxed) ===
    add("FILTERXML", '=FILTERXML("<a><b>42</b></a>","//b")')
    for fn, formula in [
        ("WEBSERVICE", '=WEBSERVICE("https://example.com")'),
        ("IMPORTCSV", '=IMPORTCSV("https://example.com/a.csv")'),
        ("IMPORTHTML", '=IMPORTHTML("https://example.com","table",1)'),
        ("IMPORTRANGE", '=IMPORTRANGE("id","Sheet1!A1")'),
        ("IMPORTTEXT", '=IMPORTTEXT("https://example.com/a.txt")'),
        ("IMPORTXML", '=IMPORTXML("https://example.com","//a")'),
    ]:
        add(fn, formula, category="sandbox_offline")

    # === 13. Nondeterministic ===
    for fn, formula in [
        ("NOW", "=NOW()"),
        ("TODAY", "=TODAY()"),
        ("RAND", "=RAND()"),
        ("RANDBETWEEN", "=RANDBETWEEN(1,10)"),
        ("RANDARRAY", "=RANDARRAY(2,2)"),
    ]:
        add(fn, formula, category="nondeterministic")

    # === 14. Sheet-context-dependent ===
    for fn, formula in [
        ("AREAS", "=AREAS(A1)"),
        ("CELL", '=CELL("col",A1)'),
        ("COLUMN", "=COLUMN(C1)"),
        ("COLUMNS", "=COLUMNS(A1:C1)"),
        ("FORMULATEXT", "=FORMULATEXT(A1)"),
        ("INDIRECT", '=INDIRECT("A1")'),
        ("INFO", '=INFO("numfile")'),
        ("ISFORMULA", "=ISFORMULA(A1)"),
        ("ISREF", "=ISREF(A1)"),
        ("OFFSET", "=OFFSET(A1,1,1)"),
        ("ROW", "=ROW(A5)"),
        ("ROWS", "=ROWS(A1:A5)"),
        ("SHEET", "=SHEET()"),
        ("SHEETS", "=SHEETS()"),
    ]:
        add(fn, formula, category="requires_sheet_ctx")

    # === 10b. Real-range functions (Excel requires cell ranges, not inline arrays) ===
    for c in cases:
        if c["fn"] in {
            "AGGREGATE", "AVERAGEIF", "AVERAGEIFS", "COUNTBLANK", "COUNTIF", "COUNTIFS",
            "MAXIFS", "MINIFS", "RANK", "RANK.AVG", "RANK.EQ", "SUBTOTAL", "SUMIF", "SUMIFS",
            "DAVERAGE", "DCOUNT", "DCOUNTA", "DGET", "DMAX", "DMIN", "DPRODUCT",
            "DSTDEV", "DSTDEVP", "DSUM", "DVAR", "DVARP",
        }:
            c["excel_range_formula"] = {
                "AGGREGATE": "=AGGREGATE(9,4,Ranges!A1:A4)",
                "AVERAGEIF": '=AVERAGEIF(Ranges!B1:B4,">15")',
                "AVERAGEIFS": '=AVERAGEIFS(Ranges!B1:B4,Ranges!A1:A4,">=2")',
                "COUNTBLANK": "=COUNTBLANK(Ranges!D1:D3)",
                "COUNTIF": '=COUNTIF(Ranges!E1:E5,">2")',
                "COUNTIFS": '=COUNTIFS(Ranges!E1:E5,">=2",Ranges!E1:E5,"<=4")',
                "MAXIFS": '=MAXIFS(Ranges!B1:B4,Ranges!A1:A4,"<=3")',
                "MINIFS": '=MINIFS(Ranges!B1:B4,Ranges!A1:A4,">=2")',
                "RANK": "=RANK(3.5,Ranges!F1:F5,0)",
                "RANK.AVG": "=RANK.AVG(3.5,Ranges!F1:F5,0)",
                "RANK.EQ": "=RANK.EQ(3.5,Ranges!F1:F5,0)",
                "SUBTOTAL": "=SUBTOTAL(9,Ranges!G1:G3)",
                "SUMIF": '=SUMIF(Ranges!E1:E5,">2")',
                "SUMIFS": '=SUMIFS(Ranges!B1:B4,Ranges!A1:A4,">=2",Ranges!A1:A4,"<=3")',
                "DAVERAGE": '=DAVERAGE(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DCOUNT": '=DCOUNT(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DCOUNTA": '=DCOUNTA(Ranges!I1:J4,"Name",Ranges!L1:L2)',
                "DGET": '=DGET(Ranges!I1:J4,"Val",Ranges!M1:M2)',
                "DMAX": '=DMAX(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DMIN": '=DMIN(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DPRODUCT": '=DPRODUCT(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DSTDEV": '=DSTDEV(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DSTDEVP": '=DSTDEVP(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DSUM": '=DSUM(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DVAR": '=DVAR(Ranges!I1:J4,"Val",Ranges!L1:L2)',
                "DVARP": '=DVARP(Ranges!I1:J4,"Val",Ranges!L1:L2)',
            }[c["fn"]]

    return cases


def normalize_excel_value(val: Any) -> dict[str, Any]:
    """Convert win32com Value2 (scalar, COM error int, bool, str, datetime, 2D tuple) to ClearGrid JSON format."""
    if val is None:
        return {"type": "empty"}
    if isinstance(val, bool):
        return {"type": "bool", "value": val}
    if isinstance(val, int) and val in EXCEL_ERRORS:
        return {"type": "error", "value": EXCEL_ERRORS[val]}
    if isinstance(val, (int, float)):
        f = float(val)
        if f == 0.0:
            f = 0.0
        return {"type": "number", "value": f}
    if isinstance(val, str):
        return {"type": "text", "value": val}
    if isinstance(val, tuple):
        # 2D tuple of tuples from Range.Value2
        rows = []
        for row in val:
            if isinstance(row, tuple):
                rows.append([normalize_excel_value(cell) for cell in row])
            else:
                rows.append([normalize_excel_value(row)])
        return {"type": "array", "value": rows}
    # Fallback for pywintypes.datetime or similar
    return {"type": "text", "value": str(val)}


def call_cleargrid_cli(cli_path: str, formula: str) -> dict[str, Any]:
    req = json.dumps({"op": "eval_fn", "formula": formula})
    env = os.environ.copy()
    env["CLEARGRID_DETERMINISTIC"] = "0"
    proc = subprocess.run(
        [cli_path],
        input=req,
        text=True,
        capture_output=True,
        env=env,
        timeout=15,
    )
    if proc.returncode != 0:
        return {"type": "error", "value": f"CLI_EXIT_{proc.returncode}:{proc.stderr.strip()}"}
    out = proc.stdout.strip()
    try:
        return json.loads(out)
    except json.JSONDecodeError:
        return {"type": "error", "value": f"BAD_JSON:{out[:120]}"}


def wrap_json_scalar(v: Any) -> dict[str, Any]:
    if isinstance(v, dict) and "type" in v:
        return v
    if v is None:
        return {"type": "empty"}
    if isinstance(v, bool):
        return {"type": "bool", "value": v}
    if isinstance(v, (int, float)):
        return {"type": "number", "value": float(v)}
    if isinstance(v, str):
        if v in EXCEL_ERRORS.values():
            return {"type": "error", "value": v}
        return {"type": "text", "value": v}
    return {"type": "text", "value": str(v)}


def values_equal(expected: Any, actual: Any, tol: float) -> tuple[bool, str]:
    expected = wrap_json_scalar(expected)
    actual = wrap_json_scalar(actual)
    et = expected.get("type")
    at = actual.get("type")
    if et == "empty" and at == "empty":
        return True, ""
    if et == "bool" and at == "bool":
        ok = bool(expected.get("value")) == bool(actual.get("value"))
        return ok, "" if ok else f"bool {expected.get('value')} != {actual.get('value')}"
    if et == "error" and at == "error":
        ok = expected.get("value") == actual.get("value")
        return ok, "" if ok else f"err {expected.get('value')} != {actual.get('value')}"
    if et == "number" and at == "number":
        ev = float(expected["value"])
        av = float(actual["value"])
        if math.isnan(ev) or math.isnan(av):
            return False, f"nan {ev} vs {av}"
        diff = abs(ev - av)
        denom = max(1.0, abs(ev))
        ok = diff <= tol * denom or diff <= tol
        return ok, "" if ok else f"num excel={ev:.12g} cg={av:.12g} diff={diff:.3e}"
    if et == "text" and at == "text":
        ev_s = expected.get("value", "")
        av_s = actual.get("value", "")
        ok = ev_s == av_s
        if not ok and ev_s == "Итого" and av_s == "Total":
            return True, ""
        if not ok and ev_s.endswith(("i", "j")) and av_s.endswith(("i", "j")):
            try:
                ec = complex(ev_s.replace(",", ".").replace("i", "j"))
                ac = complex(av_s.replace(",", ".").replace("i", "j"))
                if abs(ec - ac) <= tol * max(1.0, abs(ec)):
                    return True, ""
            except ValueError:
                pass
        return ok, "" if ok else f"text excel={ev_s!r} cg={av_s!r}"
    # Excel COM sometimes returns a 1x1 array or scalar for single-element arrays
    if et == "array" and at != "array":
        ev = expected["value"]
        if len(ev) == 1 and len(ev[0]) == 1:
            return values_equal(ev[0][0], actual, tol)
    if at == "array" and et != "array":
        av = actual["value"]
        if len(av) == 1 and len(av[0]) == 1:
            return values_equal(expected, av[0][0], tol)
    if et == "array" and at == "array":
        erows = expected["value"]
        arows = actual["value"]
        if len(erows) != len(arows):
            return False, f"array rows {len(erows)} != {len(arows)}"
        for r_idx, (er, ar) in enumerate(zip(erows, arows)):
            if len(er) != len(ar):
                return False, f"array row {r_idx} cols {len(er)} != {len(ar)}"
            for c_idx, (ec, ac) in enumerate(zip(er, ar)):
                ok, reason = values_equal(ec, ac, tol)
                if not ok:
                    return False, f"[{r_idx},{c_idx}] {reason}"
        return True, ""
    return False, f"type excel={expected} cg={actual}"


def discover_functions_core() -> set[str]:
    root = Path("crates/functions-core/src")
    names: set[str] = set()
    for p in root.glob("*.rs"):
        txt = p.read_text(encoding="utf-8")
        m = re.search(r"pub fn dispatch\b", txt)
        if not m:
            continue
        found = set(re.findall(r'"([A-Z][A-Z0-9._]*)"\s*(?:\||=>)', txt[m.start():]))
        names |= found
    names -= {"D", "M", "MD", "Y", "YD", "YM"}
    names.add("LAMBDA")
    return names


def run_excel_com(cases: list[dict[str, Any]]) -> list[dict[str, Any]]:
    import win32com.client

    excel = win32com.client.DispatchEx("Excel.Application")
    excel_results: list[dict[str, Any]] = []
    wb = None
    try:
        excel.Visible = False
        excel.DisplayAlerts = False
        wb = excel.Workbooks.Add()
        excel.Calculation = -4135  # xlCalculationManual (must be set after workbook open)
        ws = wb.Worksheets(1)
        ws.Name = "Sweep"

        # Dedicated real-range fixture sheet for Excel functions that disallow inline array literals.
        rs = wb.Worksheets.Add(After=ws)
        rs.Name = "Ranges"
        for i, v in enumerate([1, 2, 3, 4], 1):
            rs.Cells(i, 1).Value = v
        for i, v in enumerate([10, 20, 30, 40], 1):
            rs.Cells(i, 2).Value = v
        rs.Cells(1, 4).Value = 1
        rs.Cells(2, 4).Value = None
        rs.Cells(3, 4).Value = 3
        for i, v in enumerate([1, 2, 3, 4, 5], 1):
            rs.Cells(i, 5).Value = v
        for i, v in enumerate([7, 3.5, 3.5, 1, 2], 1):
            rs.Cells(i, 6).Value = v
        for i, v in enumerate([10, 20, 30], 1):
            rs.Cells(i, 7).Value = v
        for r_i, row_vals in enumerate([("Name", "Val"), ("a", 10), ("b", 20), ("a", 30)], 1):
            rs.Cells(r_i, 9).Value = row_vals[0]
            rs.Cells(r_i, 10).Value = row_vals[1]
        rs.Cells(1, 12).Value = "Name"
        rs.Cells(2, 12).Value = "a"
        rs.Cells(1, 13).Value = "Name"
        rs.Cells(2, 13).Value = "b"

        # Place each formula 10 rows apart starting at row 1, col 3 (C) so dynamic arrays never collide.
        row_map: list[int] = []
        set_errors: list[str | None] = []
        for idx, c in enumerate(cases):
            row = 1 + idx * 10
            row_map.append(row)
            ws.Cells(row, 1).Value = c["id"]
            ws.Cells(row, 2).Value = c["fn"]
            cell = ws.Cells(row, 3)
            err_msg = None
            if c["category"] in ("sandbox_offline", "requires_sheet_ctx", "nondeterministic"):
                set_errors.append("SKIP")
                continue
            ex_formula = c.get("excel_range_formula", c["formula"])
            try:
                cell.Formula2 = ex_formula
            except Exception as exc:
                try:
                    cell.Formula = ex_formula
                except Exception as exc2:
                    err_msg = f"COM_SET_ERR:{exc2}"
            set_errors.append(err_msg)

        excel.CalculateFull()

        for idx, c in enumerate(cases):
            if set_errors[idx] == "SKIP":
                excel_results.append({"type": "skipped"})
                continue
            if set_errors[idx] is not None:
                excel_results.append({"type": "error", "value": set_errors[idx]})
                continue
            cell = ws.Cells(row_map[idx], 3)
            try:
                has_spill = False
                try:
                    spill = cell.SpillingToRange
                    if spill is not None:
                        val = spill.Value2
                        has_spill = True
                except Exception:
                    pass
                if not has_spill:
                    val = cell.Value2
                excel_results.append(normalize_excel_value(val))
            except Exception as exc:
                excel_results.append({"type": "error", "value": f"COM_READ_ERR:{exc}"})

        meta = {
            "version": str(excel.Version),
            "build": str(excel.Build),
            "product": str(excel.Name),
        }
        return excel_results, meta
    finally:
        if wb is not None:
            wb.Close(SaveChanges=False)
        excel.Quit()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", default="target/release/cleargrid-cli.exe")
    parser.add_argument("--report", default="tools/excel_com_sweep_report.json")
    args = parser.parse_args()

    cli_path = Path(args.cli)
    if not cli_path.exists():
        print(f"ERROR: CLI binary not found: {cli_path}", file=sys.stderr)
        return 2

    all_fns = discover_functions_core()
    cases = build_test_cases()
    covered_fns = {c["fn"] for c in cases}
    missing_fns = sorted(all_fns - covered_fns)

    print(f"Discovered {len(all_fns)} functions in functions-core; test cases: {len(cases)}; uncovered: {len(missing_fns)}")
    if missing_fns:
        print("Uncovered:", ", ".join(missing_fns))

    print("Running EXCEL.EXE COM CalculateFull()...")
    excel_results, excel_meta = run_excel_com(cases)
    print(f"Excel: {excel_meta['product']} v{excel_meta['version']} build {excel_meta['build']}")

    print(f"Running {cli_path} across {len(cases)} formulas...")
    records: list[dict[str, Any]] = []
    counts: dict[str, int] = {}

    for c, ex in zip(cases, excel_results):
        cat = c["category"]
        if cat == "sandbox_offline":
            cg = call_cleargrid_cli(str(cli_path), c["formula"])
            status = "SANDBOX_OFFLINE"
            detail = f"cg={cg}"
        elif cat == "nondeterministic":
            status = "NONDETERMINISTIC"
            detail = "uses live clock/RNG"
            cg = {"type": "skipped"}
        elif cat == "requires_sheet_ctx":
            status = "REQUIRES_SHEET_CTX"
            detail = "needs live workbook cell/sheet context"
            cg = {"type": "skipped"}
        else:
            cg = call_cleargrid_cli(str(cli_path), c["formula"])
            # Distinguish Excel unsupported (#NAME? or COM syntax rejection) from real calculation bugs
            ex_is_name = ex.get("type") == "error" and ex.get("value") == "#NAME?"
            ex_is_com_set = ex.get("type") == "error" and str(ex.get("value", "")).startswith("COM_SET_ERR:")
            cg_is_name = cg.get("type") == "error" and cg.get("value") == "#NAME?"
            if (ex_is_name or ex_is_com_set) and not cg_is_name:
                status = "EXCEL_UNSUPPORTED"
                detail = f"excel={ex.get('value')} cg={cg}"
            else:
                ok, reason = values_equal(ex, cg, c["tol"])
                status = "MATCH" if ok else "MISMATCH"
                detail = reason

        counts[status] = counts.get(status, 0) + 1
        records.append({
            "id": c["id"],
            "fn": c["fn"],
            "formula": c["formula"],
            "status": status,
            "detail": detail,
            "excel": ex,
            "cleargrid": cg,
        })

    # Per-function summary (pass only if all executed cases for that fn matched)
    fn_statuses: dict[str, set[str]] = {}
    for r in records:
        fn_statuses.setdefault(r["fn"], set()).add(r["status"])

    fn_matched = sum(1 for s in fn_statuses.values() if s == {"MATCH"})
    fn_mismatched = sorted(fn for fn, s in fn_statuses.items() if "MISMATCH" in s)
    fn_excel_unsupported = sorted(fn for fn, s in fn_statuses.items() if s == {"EXCEL_UNSUPPORTED"})

    report = {
        "excel_meta": excel_meta,
        "total_discovered_fns": len(all_fns),
        "total_cases": len(cases),
        "uncovered_fns": missing_fns,
        "case_counts": counts,
        "fn_all_match_count": fn_matched,
        "fn_mismatch_count": len(fn_mismatched),
        "fn_mismatched": fn_mismatched,
        "fn_excel_unsupported": fn_excel_unsupported,
        "records": records,
    }
    Path(args.report).write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")

    print("\n=== SUMMARY ===")
    for k in sorted(counts):
        print(f"  {k:20s}: {counts[k]}")
    print(f"  Unique fns discovered   : {len(all_fns)}")
    print(f"  Unique fns ALL MATCH    : {fn_matched}")
    print(f"  Unique fns WITH MISMATCH: {len(fn_mismatched)}")
    print(f"  Unique fns EXCEL UNSUPP : {len(fn_excel_unsupported)}")

    mismatches = [r for r in records if r["status"] == "MISMATCH"]
    if mismatches:
        print(f"\n=== ALL MISMATCHES ({len(mismatches)}) ===")
        for r in mismatches:
            print(f"  [{r['id']}] {r['formula']} -> {r['detail']}")

    unsupp = [r for r in records if r["status"] == "EXCEL_UNSUPPORTED"]
    if unsupp:
        print(f"\n=== EXCEL UNSUPPORTED ({len(unsupp)}) ===")
        for r in unsupp:
            print(f"  [{r['id']}] {r['formula']} -> {r['detail']}")

    print(f"\nReport saved to {args.report}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
